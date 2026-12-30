//! Multi-provider Cloud Speech-to-Text client matching Spokenly's BYOK presets.
//!
//! Supports all 18 Spokenly dictation providers through real Rust HTTP adapters
//! (no stubs, no temporary files on disk — mono 16 kHz PCM `f32` is encoded
//! directly into an in-memory WAV via `hound`):
//!
//! - OpenAI-compatible multipart: `groq`, `openai`, `openrouter`, `mistral`, `cartesia`, `fireworks`, `custom`
//! - Native adapters: `elevenlabs`, `vercel_ai_gateway`, `gemini`, `deepgram`, `assemblyai`,
//!   `microsoft_foundry` (Azure Speech), `cohere`, `sarvam`, `straico`, `alibaba`, `xai`

use crate::settings::SttProvider;
use anyhow::{anyhow, bail, Result};
use log::{info, warn};
use reqwest::multipart::{Form, Part};
use reqwest::Client;
use serde_json::{json, Value};
use std::io::Cursor;
use std::time::{Duration, Instant};

const SAMPLE_RATE: u32 = 16_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const TEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_UPLOAD_BYTES: usize = 24 * 1024 * 1024;
const MAX_PROMPT_CHARS: usize = 800;
const ASSEMBLYAI_POLL_TIMEOUT: Duration = Duration::from_secs(90);

/// Extra per-provider options passed from `AppSettings` (matching Spokenly's Settings modal).
#[derive(Clone, Debug, Default)]
pub struct SttOptions {
    pub language: String,
    pub prompt: String,
    pub mode: String,
    pub keyterms: String,
    pub custom_words: Vec<String>,
}

/// Validate and normalize a user-configured base URL into an OpenAI-compatible
/// `/audio/transcriptions` endpoint URL without corrupting query strings.
pub fn normalize_transcriptions_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        bail!("Please enter a Base URL for your Cloud API provider.");
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        bail!("Base URL must start with http:// or https://");
    }
    let mut parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| anyhow!("Invalid Base URL format."))?;
    let path = parsed.path().trim_end_matches('/');
    let next_path = if path.ends_with("/audio/transcriptions") {
        path.to_string()
    } else if ["/v1", "/v2", "/v3", "/v4"].iter().any(|s| path.ends_with(s)) {
        format!("{path}/audio/transcriptions")
    } else {
        format!("{path}/v1/audio/transcriptions")
    };
    parsed.set_path(&next_path);
    Ok(parsed.to_string())
}

/// Derive a lightweight `/models` endpoint URL for OpenAI-compatible connection testing.
pub fn normalize_models_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        bail!("Please enter a Base URL for your Cloud API provider.");
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        bail!("Base URL must start with http:// or https://");
    }
    let mut parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| anyhow!("Invalid Base URL format."))?;
    let raw_path = parsed.path().trim_end_matches('/');
    let root = raw_path
        .strip_suffix("/audio/transcriptions")
        .unwrap_or(raw_path)
        .trim_end_matches('/');
    let next_path = if ["/v1", "/v2", "/v3", "/v4"].iter().any(|s| root.ends_with(s)) {
        format!("{root}/models")
    } else {
        format!("{root}/v1/models")
    };
    parsed.set_path(&next_path);
    Ok(parsed.to_string())
}

/// Encode mono 16 kHz `f32` PCM samples into an in-memory 16-bit PCM WAV buffer.
pub fn encode_pcm_to_wav(samples: &[f32]) -> Result<Vec<u8>> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::with_capacity(44 + samples.len() * 2));
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec)?;
        for &s in samples {
            let clamped = s.clamp(-1.0, 1.0);
            let sample_i16 = (clamped * i16::MAX as f32).round() as i16;
            writer.write_sample(sample_i16)?;
        }
        writer.finalize()?;
    }
    Ok(cursor.into_inner())
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() { input[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn merge_keyterms(keyterms_csv: &str, custom_words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in keyterms_csv.split(',').chain(custom_words.iter().map(|s| s.as_str())) {
        let w = raw.trim();
        if !w.is_empty() && !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(w)) {
            out.push(w.to_string());
        }
    }
    out
}

fn build_prompt(user_prompt: &str, keyterms: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    let p = user_prompt.trim();
    if !p.is_empty() {
        parts.push(p.to_string());
    }
    if !keyterms.is_empty() {
        parts.push(keyterms.join(", "));
    }
    if parts.is_empty() {
        return None;
    }
    let joined = parts.join(". ");
    if joined.chars().count() > MAX_PROMPT_CHARS {
        Some(joined.chars().take(MAX_PROMPT_CHARS).collect())
    } else {
        Some(joined)
    }
}

fn clean_lang(lang: &str) -> Option<&str> {
    let t = lang.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(t)
    }
}

pub(crate) fn is_localhost_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn extract_error_message(body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<Value>(body) {
        if let Some(msg) = json
            .pointer("/error/message")
            .or_else(|| json.pointer("/detail/message"))
            .or_else(|| json.get("detail"))
            .or_else(|| json.get("message"))
            .or_else(|| json.get("err_msg"))
            .or_else(|| json.get("error"))
            .and_then(|v| v.as_str())
        {
            return msg.trim().to_string();
        }
    }
    let snippet: String = body.trim().chars().take(240).collect();
    if snippet.is_empty() {
        "Empty error response".to_string()
    } else {
        snippet
    }
}

fn check_status(label: &str, status: reqwest::StatusCode, body: &str) -> Result<()> {
    if status.is_success() {
        return Ok(());
    }
    let detail = extract_error_message(body);
    if status.as_u16() == 401 || status.as_u16() == 403 {
        bail!("Unauthorized ({status}) from {label}: {detail}");
    }
    bail!("{label} API error ({status}): {detail}");
}

fn build_client(timeout: Duration, base_url: &str) -> Result<Client> {
    use std::sync::OnceLock;
    let is_local = is_localhost_url(base_url);
    let is_test = timeout <= TEST_TIMEOUT;
    let make = || -> Client {
        let mut builder = Client::builder()
            .pool_idle_timeout(Duration::from_secs(180))
            .tcp_keepalive(Duration::from_secs(15))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(timeout)
            .user_agent(format!("Saystroke/{}", env!("CARGO_PKG_VERSION")));
        if is_local {
            builder = builder.no_proxy();
        }
        builder.build().unwrap_or_else(|_| Client::new())
    };
    match (is_test, is_local) {
        (false, false) => {
            static C: OnceLock<Client> = OnceLock::new();
            Ok(C.get_or_init(make).clone())
        }
        (false, true) => {
            static C: OnceLock<Client> = OnceLock::new();
            Ok(C.get_or_init(make).clone())
        }
        (true, false) => {
            static C: OnceLock<Client> = OnceLock::new();
            Ok(C.get_or_init(make).clone())
        }
        (true, true) => {
            static C: OnceLock<Client> = OnceLock::new();
            Ok(C.get_or_init(make).clone())
        }
    }
}

/// Resolve the actual origin URL that `transcribe_audio` will connect to for
/// a given Cloud STT provider and mode (used for TLS pre-warming).
pub fn prewarm_url_for_provider(provider: &SttProvider, mode: &str) -> Option<String> {
    let target = match provider.id.as_str() {
        "elevenlabs" => "https://api.elevenlabs.io/",
        "deepgram" => "https://api.deepgram.com/",
        "gemini" => "https://generativelanguage.googleapis.com/",
        "cartesia" => "https://api.cartesia.ai/",
        "cohere" => "https://api.cohere.com/",
        "sarvam" => "https://api.sarvam.ai/",
        "vercel_ai_gateway" => "https://ai-gateway.vercel.sh/",
        "straico" => "https://api.straico.com/",
        "xai" => "https://api.x.ai/",
        "assemblyai" => match mode.trim().to_ascii_lowercase().as_str() {
            "dictation" => "https://dictation.assemblyai.com/",
            "batch" | "async" => "https://api.assemblyai.com/",
            _ => "https://sync.assemblyai.com/",
        },
        _ => provider.base_url.trim(),
    };
    if target.is_empty()
        || is_localhost_url(target)
        || target.to_ascii_lowercase().contains("your-resource")
    {
        return None;
    }
    let parsed = reqwest::Url::parse(target).ok()?;
    let host = parsed.host_str()?;
    Some(match parsed.port() {
        Some(port) => format!("{}://{host}:{port}/", parsed.scheme()),
        None => format!("{}://{host}/", parsed.scheme()),
    })
}

/// Pre-warm DNS, TCP, and TLS to the active Cloud STT origin while the user is
/// speaking. Sends an unauthenticated `HEAD` with no audio, no key, and no cost.
pub async fn prewarm(provider: &SttProvider, mode: &str) {
    let Some(origin) = prewarm_url_for_provider(provider, mode) else {
        return;
    };
    let Ok(client) = build_client(REQUEST_TIMEOUT, &origin) else {
        return;
    };
    let _ = client
        .head(&origin)
        .timeout(Duration::from_secs(4))
        .send()
        .await;
    log::debug!("Pre-warmed STT connection pool for {origin}");
}

fn wav_part(wav_bytes: Vec<u8>) -> Result<Part> {
    Ok(Part::bytes(wav_bytes)
        .file_name("audio.wav")
        .mime_str("audio/wav")?)
}

/// Transcribe mono 16 kHz `f32` audio using any of the 18 configured Spokenly-style providers.
pub async fn transcribe_audio(
    provider: &SttProvider,
    api_key: &str,
    model: &str,
    samples: &[f32],
    opts: &SttOptions,
) -> Result<String> {
    let key = api_key.trim();
    let model = model.trim();
    let needs_key = !is_localhost_url(&provider.base_url);
    if needs_key && key.is_empty() {
        bail!("API key is missing for {}. Add it in Models → Your API Keys.", provider.label);
    }

    let wav_bytes = encode_pcm_to_wav(samples)?;
    if wav_bytes.len() > MAX_UPLOAD_BYTES {
        let mb = wav_bytes.len() as f64 / (1024.0 * 1024.0);
        bail!("Recording is too large ({mb:.1} MB, limit 24 MB). Switch to a local model for long files.");
    }

    let keyterms = merge_keyterms(&opts.keyterms, &opts.custom_words);
    let client = build_client(REQUEST_TIMEOUT, &provider.base_url)?;
    info!(
        "Cloud STT request: provider={} model={} wav_bytes={}",
        provider.id,
        model,
        wav_bytes.len()
    );

    let text = match provider.id.as_str() {
        "elevenlabs" => transcribe_elevenlabs(&client, key, model, wav_bytes, opts, &keyterms).await?,
        "deepgram" => transcribe_deepgram(&client, key, model, wav_bytes, opts, &keyterms).await?,
        "assemblyai" => transcribe_assemblyai(&client, key, model, wav_bytes, opts, &keyterms).await?,
        "gemini" => transcribe_gemini(&client, key, model, &wav_bytes, opts, &keyterms).await?,
        "cartesia" => transcribe_cartesia(&client, key, model, wav_bytes, opts).await?,
        "cohere" => transcribe_cohere(&client, key, model, wav_bytes, opts).await?,
        "sarvam" => transcribe_sarvam(&client, key, model, wav_bytes, opts).await?,
        "microsoft_foundry" => {
            transcribe_azure(&client, &provider.base_url, key, model, wav_bytes, opts, &keyterms).await?
        }
        "vercel_ai_gateway" => transcribe_vercel(&client, key, model, &wav_bytes, opts).await?,
        "alibaba" => transcribe_alibaba(&client, &provider.base_url, key, model, &wav_bytes, opts, &keyterms).await?,
        "straico" => transcribe_straico(&client, key, model, wav_bytes, opts).await?,
        "xai" => transcribe_xai(&client, key, wav_bytes, opts, &keyterms).await?,
        _ => {
            // OpenAI-compatible multipart: groq, openai, openrouter, mistral, fireworks, custom
            transcribe_openai_compat(&client, provider, key, model, wav_bytes, opts, &keyterms).await?
        }
    };

    info!(
        "Cloud STT succeeded via {} ({}) -> {} chars",
        provider.label,
        model,
        text.chars().count()
    );
    Ok(text)
}

async fn transcribe_openai_compat(
    client: &Client,
    provider: &SttProvider,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let endpoint = normalize_transcriptions_url(&provider.base_url)?;
    let eff_model = if model.is_empty() { provider.default_model.as_str() } else { model };
    if eff_model.is_empty() {
        bail!("Model ID is empty for {}.", provider.label);
    }

    let mut form = Form::new()
        .part("file", wav_part(wav_bytes)?)
        .text("model", eff_model.to_string())
        .text("response_format", "json".to_string());

    if let Some(lang) = clean_lang(&opts.language) {
        form = form.text("language", lang.to_string());
    }
    if let Some(prompt) = build_prompt(&opts.prompt, keyterms) {
        form = form.text("prompt", prompt);
    }

    let mut req = client.post(&endpoint).multipart(form);
    if !key.is_empty() {
        req = req.bearer_auth(key);
    }
    let resp = req.send().await.map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status(&provider.label, status, &body)?;

    match serde_json::from_str::<Value>(&body) {
        Ok(json) => json
            .get("text")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| anyhow!("Response from {} is missing the 'text' field.", provider.label)),
        Err(_) => bail!(
            "Invalid JSON response from {} (expected {{\"text\": ...}}). Check Base URL and proxy settings.",
            provider.label
        ),
    }
}

async fn transcribe_elevenlabs(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let eff_model = if model.is_empty() { "scribe_v3" } else { model };
    let mut form = Form::new()
        .part("file", wav_part(wav_bytes)?)
        .text("model_id", eff_model.to_string())
        .text("tag_audio_events", "false".to_string());
    if let Some(lang) = clean_lang(&opts.language) {
        form = form.text("language_code", lang.to_string());
    }
    if opts.mode.eq_ignore_ascii_case("clean") {
        form = form.text("no_verbatim", "true".to_string());
    }
    for term in keyterms.iter().take(50) {
        form = form.text("keyterms", term.clone());
    }
    let resp = client
        .post("https://api.elevenlabs.io/v1/speech-to-text")
        .header("xi-api-key", key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("ElevenLabs", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid ElevenLabs JSON"))?;
    Ok(json
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string())
}

async fn transcribe_deepgram(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let eff_model = if model.is_empty() { "nova-3" } else { model };
    if eff_model.to_ascii_lowercase().contains("flux") {
        bail!("Deepgram Flux models are streaming-only. Select nova-3 or nova-2 for batch dictation.");
    }
    let mut query: Vec<(&str, &str)> = vec![
        ("model", eff_model),
        ("punctuate", "true"),
        ("smart_format", "true"),
    ];
    if let Some(lang) = clean_lang(&opts.language) {
        query.push(("language", lang));
    } else {
        query.push(("detect_language", "true"));
    }
    for term in keyterms.iter().take(20) {
        query.push(("keyterm", term.as_str()));
    }
    let resp = client
        .post("https://api.deepgram.com/v1/listen")
        .query(&query)
        .header("Authorization", format!("Token {key}"))
        .header("Content-Type", "audio/wav")
        .body(wav_bytes)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Deepgram", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Deepgram JSON"))?;
    json.pointer("/results/channels/0/alternatives/0/transcript")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Deepgram response is missing the transcript field."))
}

fn build_assemblyai_sync_config(opts: &SttOptions, keyterms: &[String]) -> Option<Value> {
    let mut cfg = serde_json::Map::new();
    if let Some(lang) = clean_lang(&opts.language) {
        cfg.insert("language_codes".into(), json!([lang]));
    }
    if !keyterms.is_empty() {
        cfg.insert("keyterms_prompt".into(), json!(keyterms));
    }
    (!cfg.is_empty()).then_some(Value::Object(cfg))
}

async fn transcribe_assemblyai(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let eff_model = if model.is_empty() { "assemblyai-stt-3-7" } else { model };
    let mode_lower = opts.mode.trim().to_ascii_lowercase();
    let mode_batch = matches!(mode_lower.as_str(), "batch" | "async");
    let mode_dictation = mode_lower == "dictation";
    let sync_config_json = build_assemblyai_sync_config(opts, keyterms)
        .map(|cfg| serde_json::to_string(&cfg))
        .transpose()?;

    if mode_dictation {
        let mut form = Form::new().part("audio", wav_part(wav_bytes.clone())?);
        if let Some(ref cfg_str) = sync_config_json {
            let part = Part::text(cfg_str.clone()).mime_str("application/json")?;
            form = form.part("config", part);
        }
        match client
            .post("https://dictation.assemblyai.com/v1/transcribe")
            .header("authorization", key)
            .header("X-AAI-Model", eff_model)
            .multipart(form)
            .send()
            .await
        {
            Ok(r) => {
                let status = r.status();
                let body = r.text().await.unwrap_or_default();
                if status.is_success() {
                    if let Ok(json) = serde_json::from_str::<Value>(&body) {
                        if let Some(txt) = json.get("text").and_then(|v| v.as_str()) {
                            return Ok(txt.to_string());
                        }
                    }
                    bail!("Invalid AssemblyAI dictation response.");
                } else if matches!(status.as_u16(), 400 | 404 | 405 | 422 | 501) {
                    warn!("AssemblyAI dictation returned {status}; falling back to sync/batch");
                } else {
                    check_status("AssemblyAI", status, &body)?;
                }
            }
            Err(e) => bail!("Network error: {}", e.without_url()),
        }
    }

    if !mode_batch {
        // Fast sync endpoint (matches Spokenly's default `Sync` mode).
        // Language steering and keyterms must be passed inside the JSON `config` part.
        let mut form = Form::new().part("audio", wav_part(wav_bytes.clone())?);
        if let Some(ref cfg_str) = sync_config_json {
            let part = Part::text(cfg_str.clone()).mime_str("application/json")?;
            form = form.part("config", part);
        }
        match client
            .post("https://sync.assemblyai.com/v1/transcribe")
            .header("authorization", key)
            .header("X-AAI-Model", eff_model)
            .multipart(form)
            .send()
            .await
        {
            Ok(r) => {
                let status = r.status();
                let body = r.text().await.unwrap_or_default();
                if status.is_success() {
                    if let Ok(json) = serde_json::from_str::<Value>(&body) {
                        if let Some(txt) = json.get("text").and_then(|v| v.as_str()) {
                            return Ok(txt.to_string());
                        }
                    }
                    bail!("Invalid AssemblyAI sync response.");
                } else if matches!(status.as_u16(), 400 | 404 | 405 | 422 | 501) {
                    warn!("AssemblyAI sync returned {status}; falling back to v2 upload/poll");
                } else {
                    check_status("AssemblyAI", status, &body)?;
                }
            }
            Err(e) => bail!("Network error: {}", e.without_url()),
        }
    }

    // Async v2 upload -> transcript -> poll
    let up_resp = client
        .post("https://api.assemblyai.com/v2/upload")
        .header("authorization", key)
        .header("Content-Type", "application/octet-stream")
        .body(wav_bytes)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let up_status = up_resp.status();
    let up_body = up_resp.text().await.unwrap_or_default();
    check_status("AssemblyAI upload", up_status, &up_body)?;
    let up_json: Value = serde_json::from_str(&up_body).map_err(|_| anyhow!("Invalid AssemblyAI upload JSON"))?;
    let upload_url = up_json
        .get("upload_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("AssemblyAI upload missing 'upload_url'"))?;

    let mut payload = json!({
        "audio_url": upload_url,
        "speech_models": [eff_model],
    });
    if let Some(lang) = clean_lang(&opts.language) {
        payload["language_code"] = json!(lang);
    } else {
        payload["language_detection"] = json!(true);
    }
    if !keyterms.is_empty() {
        payload["keyterms_prompt"] = json!(keyterms);
    }

    let create_resp = client
        .post("https://api.assemblyai.com/v2/transcript")
        .header("authorization", key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let cr_status = create_resp.status();
    let cr_body = create_resp.text().await.unwrap_or_default();
    check_status("AssemblyAI", cr_status, &cr_body)?;
    let cr_json: Value = serde_json::from_str(&cr_body).map_err(|_| anyhow!("Invalid AssemblyAI JSON"))?;
    let tx_id = cr_json
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("AssemblyAI response missing 'id'"))?;

    let poll_url = format!("https://api.assemblyai.com/v2/transcript/{tx_id}");
    let deadline = Instant::now() + ASSEMBLYAI_POLL_TIMEOUT;
    loop {
        if Instant::now() > deadline {
            bail!("AssemblyAI transcription timed out.");
        }
        tokio::time::sleep(Duration::from_millis(650)).await;
        let pr = client
            .get(&poll_url)
            .header("authorization", key)
            .send()
            .await
            .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
        let ps = pr.status();
        let pb = pr.text().await.unwrap_or_default();
        check_status("AssemblyAI", ps, &pb)?;
        let pj: Value = serde_json::from_str(&pb).map_err(|_| anyhow!("Invalid AssemblyAI poll JSON"))?;
        match pj.get("status").and_then(|v| v.as_str()).unwrap_or("") {
            "completed" => {
                return Ok(pj.get("text").and_then(|v| v.as_str()).unwrap_or_default().to_string());
            }
            "error" => {
                let err = pj.get("error").and_then(|v| v.as_str()).unwrap_or("Unknown error");
                bail!("AssemblyAI transcription failed: {err}");
            }
            _ => continue,
        }
    }
}

fn build_gemini_payload(
    model: &str,
    b64_audio: &str,
    opts: &SttOptions,
    keyterms: &[String],
) -> Value {
    let mut tx_cfg = serde_json::Map::new();
    if let Some(lang) = clean_lang(&opts.language) {
        tx_cfg.insert("language_codes".into(), json!([lang]));
    }
    if !keyterms.is_empty() {
        tx_cfg.insert("custom_vocabulary".into(), json!(keyterms));
    }
    let mode_lower = opts.mode.trim().to_ascii_lowercase();
    match mode_lower.as_str() {
        "verbatim" => {
            tx_cfg.insert("mode".into(), json!({ "type": "verbatim" }));
        }
        "clean" | "smart" => {
            tx_cfg.insert("mode".into(), json!({ "type": "smart" }));
        }
        _ => {}
    }

    let mut payload = json!({
        "model": model,
        "store": false,
        "input": [
            { "type": "audio", "data": b64_audio, "mime_type": "audio/wav" }
        ]
    });
    if !tx_cfg.is_empty() {
        payload["generation_config"] = json!({
            "transcription_config": Value::Object(tx_cfg)
        });
    }
    payload
}

async fn transcribe_gemini(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: &[u8],
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let eff_model = if model.is_empty() { "gemini-transcribe-1" } else { model };
    let b64 = base64_encode(wav_bytes);
    let payload = build_gemini_payload(eff_model, &b64, opts, keyterms);
    let resp = client
        .post("https://generativelanguage.googleapis.com/v1beta/interactions")
        .header("x-goog-api-key", key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Google Gemini", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Gemini JSON"))?;

    // Handle `output_text`, `text`, `steps`/`content`/`text`, and `outputs`.
    if let Some(t) = json
        .get("output_text")
        .or_else(|| json.get("text"))
        .and_then(|v| v.as_str())
    {
        return Ok(t.to_string());
    }
    if let Some(steps) = json.get("steps").and_then(|v| v.as_array()) {
        for step in steps.iter().rev() {
            if let Some(content) = step.get("content").and_then(|v| v.as_array()) {
                let joined: Vec<&str> = content
                    .iter()
                    .filter_map(|c| c.get("text").and_then(|t| t.as_str()))
                    .collect();
                if !joined.is_empty() {
                    return Ok(joined.join(" "));
                }
            } else if let Some(t) = step.get("text").and_then(|v| v.as_str()) {
                return Ok(t.to_string());
            }
        }
    }
    if let Some(outputs) = json.get("outputs").and_then(|v| v.as_array()) {
        let joined: Vec<&str> = outputs
            .iter()
            .filter_map(|o| o.get("text").and_then(|t| t.as_str()))
            .collect();
        if !joined.is_empty() {
            return Ok(joined.join(" "));
        }
    }
    Err(anyhow!("Gemini response is missing transcript text."))
}

const CARTESIA_API_VERSION: &str = "2026-08-14";

fn models_probe_url(provider_id: &str, base_url: &str) -> Result<String> {
    match provider_id {
        "cohere" => Ok("https://api.cohere.com/v1/models".to_string()),
        "xai" => Ok("https://api.x.ai/v1/models".to_string()),
        "cartesia" => Ok("https://api.cartesia.ai/models".to_string()),
        "fireworks" => Ok("https://api.fireworks.ai/inference/v1/models".to_string()),
        _ => normalize_models_url(base_url),
    }
}

async fn transcribe_cartesia(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
) -> Result<String> {
    let eff_model = if model.is_empty() { "ink-whisper" } else { model };
    let mut form = Form::new()
        .part("file", wav_part(wav_bytes)?)
        .text("model", eff_model.to_string());
    if let Some(lang) = clean_lang(&opts.language) {
        form = form.text("language", lang.to_string());
    }
    let resp = client
        .post("https://api.cartesia.ai/stt")
        .bearer_auth(key)
        .header("Cartesia-Version", CARTESIA_API_VERSION)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Cartesia", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Cartesia JSON"))?;
    json.get("text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Cartesia response missing 'text' field."))
}

async fn transcribe_cohere(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
) -> Result<String> {
    let eff_model = if model.is_empty() { "cohere-transcribe-03-2026" } else { model };
    let lang = clean_lang(&opts.language).unwrap_or("auto");
    let form = Form::new()
        .part("file", wav_part(wav_bytes)?)
        .text("model", eff_model.to_string())
        .text("language", lang.to_string());
    let resp = client
        .post("https://api.cohere.com/v2/audio/transcriptions")
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Cohere", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Cohere JSON"))?;
    json.get("text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Cohere response missing 'text' field."))
}

async fn transcribe_sarvam(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
) -> Result<String> {
    let eff_model = if model.is_empty() { "saaras:v3" } else { model };
    let mut form = Form::new()
        .part("file", wav_part(wav_bytes)?)
        .text("model", eff_model.to_string());
    if let Some(lang) = clean_lang(&opts.language) {
        form = form.text("language_code", lang.to_string());
    }
    let mode = opts.mode.trim();
    if !mode.is_empty() && !mode.eq_ignore_ascii_case("default") {
        form = form.text("mode", mode.to_ascii_lowercase());
    }
    let resp = client
        .post("https://api.sarvam.ai/speech-to-text")
        .header("api-subscription-key", key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Sarvam AI", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Sarvam JSON"))?;
    json.get("transcript")
        .or_else(|| json.get("text"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Sarvam response missing 'transcript' field."))
}

async fn transcribe_azure(
    client: &Client,
    base_url: &str,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.to_ascii_lowercase().contains("your-resource") {
        bail!("Set your Azure Speech resource Base URL (e.g. https://<name>.cognitiveservices.azure.com).");
    }
    let url = format!("{trimmed}/speechtotext/transcriptions:transcribe?api-version=2025-10-15");
    let mut def = json!({ "profanityFilterMode": "None" });
    if let Some(lang) = clean_lang(&opts.language) {
        def["locales"] = json!([lang]);
    }
    if !keyterms.is_empty() {
        def["phraseList"] = json!({ "phrases": keyterms });
    }
    if !model.is_empty() {
        def["modelOptions"] = json!({ "enhancedMode": { "enabled": true, "model": model } });
    }
    let form = Form::new()
        .part("audio", wav_part(wav_bytes)?)
        .text("definition", serde_json::to_string(&def)?);
    let resp = client
        .post(&url)
        .header("Ocp-Apim-Subscription-Key", key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Azure Speech", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Azure Speech JSON"))?;
    if let Some(phrases) = json.get("combinedPhrases").and_then(|v| v.as_array()) {
        let joined: Vec<&str> = phrases
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .collect();
        return Ok(joined.join(" "));
    }
    Err(anyhow!("Azure Speech response missing 'combinedPhrases'."))
}

fn build_vercel_payload(b64_audio: &str, model: &str, opts: &SttOptions) -> Value {
    let mut payload = json!({
        "audio": b64_audio,
        "mediaType": "audio/wav",
    });
    if let Some(lang) = clean_lang(&opts.language) {
        let provider_ns = model
            .split('/')
            .next()
            .unwrap_or("openai")
            .trim()
            .to_ascii_lowercase();
        if !provider_ns.is_empty() {
            let (field, val) = match provider_ns.as_str() {
                "elevenlabs" => ("language_code", json!(lang)),
                "google" => ("language_codes", json!([lang])),
                "openai" | "groq" | "mistral" | "fireworks" => {
                    let short = lang.split(['-', '_']).next().unwrap_or(lang);
                    ("language", json!(short))
                }
                _ => ("language", json!(lang)),
            };
            payload["providerOptions"] = json!({
                provider_ns: { field: val }
            });
        }
    }
    payload
}

async fn transcribe_vercel(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: &[u8],
    opts: &SttOptions,
) -> Result<String> {
    let eff_model = if model.is_empty() { "openai/gpt-transcribe" } else { model };
    let payload = build_vercel_payload(&base64_encode(wav_bytes), eff_model, opts);
    let resp = client
        .post("https://ai-gateway.vercel.sh/v4/ai/transcription-model")
        .bearer_auth(key)
        .header("ai-gateway-protocol-version", "0.0.1")
        .header("ai-transcription-model-specification-version", "4")
        .header("ai-model-id", eff_model)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Vercel AI Gateway", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Vercel AI Gateway JSON"))?;
    json.get("text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Vercel AI Gateway response missing 'text'."))
}

fn build_alibaba_payload(
    model: &str,
    data_uri: &str,
    opts: &SttOptions,
    keyterms: &[String],
) -> Value {
    let mut payload = json!({
        "model": model,
        "input": {
            "messages": [{
                "role": "user",
                "content": [{ "audio": data_uri }]
            }]
        }
    });
    let mut params = serde_json::Map::new();
    if !keyterms.is_empty() {
        params.insert("vocabulary".into(), json!(keyterms));
    }
    if let Some(lang) = clean_lang(&opts.language) {
        let short_lang = lang.split(['-', '_']).next().unwrap_or(lang);
        params.insert("asr_options".into(), json!({ "language": short_lang }));
    }
    if !params.is_empty() {
        payload["parameters"] = Value::Object(params);
    }
    payload
}

async fn transcribe_alibaba(
    client: &Client,
    base_url: &str,
    key: &str,
    model: &str,
    wav_bytes: &[u8],
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let base = base_url.trim().trim_end_matches('/');
    let root = if base.is_empty() { "https://dashscope-intl.aliyuncs.com" } else { base };
    let url = format!("{root}/api/v1/services/aigc/multimodal-generation/generation");
    let eff_model = if model.is_empty() { "qwen-audio-3.0-asr-flash" } else { model };
    let data_uri = format!("data:audio/wav;base64,{}", base64_encode(wav_bytes));
    let payload = build_alibaba_payload(eff_model, &data_uri, opts, keyterms);
    let resp = client
        .post(&url)
        .bearer_auth(key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("Alibaba Cloud", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid Alibaba JSON"))?;
    if let Some(t) = json
        .pointer("/output/choices/0/message/content/0/text")
        .or_else(|| json.pointer("/output/text"))
        .and_then(|v| v.as_str())
    {
        return Ok(t.to_string());
    }
    Err(anyhow!("Alibaba Cloud response missing transcript text."))
}

fn build_straico_message(language: &str) -> String {
    if let Some(lang) = clean_lang(language) {
        let name = crate::languages::language_name(lang);
        if name.eq_ignore_ascii_case(lang) {
            format!("Transcribe the attached audio verbatim in language '{lang}'.")
        } else {
            format!("Transcribe the attached audio verbatim in {name} ({lang}).")
        }
    } else {
        "Transcribe the attached audio verbatim.".to_string()
    }
}

async fn transcribe_straico(
    client: &Client,
    key: &str,
    model: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
) -> Result<String> {
    let eff_model = if model.is_empty() { "openai/gpt-4o-mini" } else { model };
    let form = Form::new().part("file", wav_part(wav_bytes)?);
    let up_resp = client
        .post("https://api.straico.com/v0/file/upload")
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let up_status = up_resp.status();
    let up_body = up_resp.text().await.unwrap_or_default();
    check_status("Straico upload", up_status, &up_body)?;
    let up_json: Value = serde_json::from_str(&up_body).map_err(|_| anyhow!("Invalid Straico upload JSON"))?;
    let file_url = up_json
        .pointer("/data/url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Straico upload response missing /data/url"))?;

    let payload = json!({
        "models": [eff_model],
        "message": build_straico_message(&opts.language),
        "file_urls": [file_url],
        "display_transcripts": true
    });
    let comp_resp = client
        .post("https://api.straico.com/v1/prompt/completion")
        .bearer_auth(key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let cs = comp_resp.status();
    let cb = comp_resp.text().await.unwrap_or_default();
    check_status("Straico", cs, &cb)?;
    let cj: Value = serde_json::from_str(&cb).map_err(|_| anyhow!("Invalid Straico completion JSON"))?;
    cj.pointer("/data/transcripts/0/text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Straico response missing transcript."))
}

async fn transcribe_xai(
    client: &Client,
    key: &str,
    wav_bytes: Vec<u8>,
    opts: &SttOptions,
    keyterms: &[String],
) -> Result<String> {
    let mut form = Form::new()
        .part("file", wav_part(wav_bytes)?)
        .text("format", "true".to_string());
    if let Some(lang) = clean_lang(&opts.language) {
        form = form.text("language", lang.to_string());
    }
    for term in keyterms.iter().take(50) {
        form = form.text("keyterm", term.clone());
    }
    let resp = client
        .post("https://api.x.ai/v1/stt")
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    check_status("xAI", status, &body)?;
    let json: Value = serde_json::from_str(&body).map_err(|_| anyhow!("Invalid xAI JSON"))?;
    json.get("text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("xAI response missing 'text'."))
}

/// Provider-specific lightweight connection/auth test matching Spokenly's `Test & Save`.
pub async fn test_connection(
    provider_id: &str,
    base_url: &str,
    api_key: &str,
    model: &str,
) -> Result<String> {
    let key = api_key.trim();
    let model = model.trim();
    if key.is_empty() && !is_localhost_url(base_url) {
        bail!("API key is empty.");
    }
    let client = build_client(TEST_TIMEOUT, base_url)?;

    match provider_id {
        "assemblyai" => {
            let r = client
                .get("https://api.assemblyai.com/v2/transcript?limit=1")
                .header("authorization", key)
                .send()
                .await
                .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
            let s = r.status();
            let b = r.text().await.unwrap_or_default();
            check_status("AssemblyAI", s, &b)?;
            Ok("Connection tested".to_string())
        }
        "straico" => {
            let r = client
                .get("https://api.straico.com/v0/user")
                .bearer_auth(key)
                .send()
                .await
                .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
            let s = r.status();
            let b = r.text().await.unwrap_or_default();
            check_status("Straico", s, &b)?;
            Ok("Connection tested".to_string())
        }
        "deepgram" => {
            if model.to_ascii_lowercase().contains("flux") {
                bail!("Deepgram Flux models are streaming-only. Use nova-3.");
            }
            let r = client
                .get("https://api.deepgram.com/v1/projects")
                .header("Authorization", format!("Token {key}"))
                .send()
                .await
                .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
            let s = r.status();
            let b = r.text().await.unwrap_or_default();
            check_status("Deepgram", s, &b)?;
            Ok("Connection tested".to_string())
        }
        "elevenlabs" => {
            let r = client
                .get("https://api.elevenlabs.io/v1/user")
                .header("xi-api-key", key)
                .send()
                .await
                .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
            let s = r.status();
            let b = r.text().await.unwrap_or_default();
            check_status("ElevenLabs", s, &b)?;
            Ok("Connection tested".to_string())
        }
        "gemini" => {
            let r = client
                .get("https://generativelanguage.googleapis.com/v1beta/models")
                .header("x-goog-api-key", key)
                .send()
                .await
                .map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
            let s = r.status();
            let b = r.text().await.unwrap_or_default();
            check_status("Google Gemini", s, &b)?;
            Ok("Connection tested".to_string())
        }
        "sarvam" => {
            // Tiny silent 0.25s WAV verifies Sarvam auth header cleanly.
            let silence = vec![0.0_f32; 4_000];
            let pr = SttProvider {
                id: "sarvam".into(),
                label: "Sarvam AI".into(),
                base_url: "https://api.sarvam.ai".into(),
                allow_base_url_edit: false,
                default_model: "saaras:v3".into(),
                reusable_llm_provider_id: None,
            };
            let _ = transcribe_audio(&pr, key, model, &silence, &SttOptions::default()).await?;
            Ok("Connection tested".to_string())
        }
        "microsoft_foundry" => {
            let trimmed = base_url.trim().trim_end_matches('/');
            if trimmed.is_empty() || trimmed.to_ascii_lowercase().contains("your-resource") {
                bail!("Enter your Azure Speech resource Base URL.");
            }
            let silence = vec![0.0_f32; 4_000];
            let pr = SttProvider {
                id: "microsoft_foundry".into(),
                label: "Azure Speech".into(),
                base_url: trimmed.to_string(),
                allow_base_url_edit: true,
                default_model: model.to_string(),
                reusable_llm_provider_id: None,
            };
            let _ = transcribe_audio(&pr, key, model, &silence, &SttOptions::default()).await?;
            Ok("Connection tested".to_string())
        }
        "alibaba" | "vercel_ai_gateway" => {
            let silence = vec![0.0_f32; 4_000];
            let pr = SttProvider {
                id: provider_id.to_string(),
                label: if provider_id == "alibaba" { "Alibaba Cloud" } else { "Vercel AI Gateway" }.to_string(),
                base_url: base_url.to_string(),
                allow_base_url_edit: provider_id == "alibaba",
                default_model: model.to_string(),
                reusable_llm_provider_id: None,
            };
            let _ = transcribe_audio(&pr, key, model, &silence, &SttOptions::default()).await?;
            Ok("Connection tested".to_string())
        }
        _ => {
            // OpenAI-compatible GET /models check (groq, openai, openrouter, mistral, cartesia, cohere, fireworks, xai, custom)
            let tx_url = normalize_transcriptions_url(base_url)?;
            let models_url = models_probe_url(provider_id, base_url)?;
            let mut req = client.get(&models_url);
            if provider_id == "cartesia" {
                req = req.header("Cartesia-Version", CARTESIA_API_VERSION);
            }
            if !key.is_empty() {
                req = req.bearer_auth(key);
            }
            let r = req.send().await.map_err(|e| anyhow!("Network error: {}", e.without_url()))?;
            let status = r.status();
            let body = r.text().await.unwrap_or_default();
            if status.as_u16() == 401 || status.as_u16() == 403 {
                check_status(provider_id, status, &body)?;
            }
            if !status.is_success() {
                if status.as_u16() == 404 && is_localhost_url(&tx_url) {
                    return Ok(format!("Server reachable; will POST to {tx_url}"));
                }
                check_status(provider_id, status, &body)?;
            }
            Ok("Connection tested".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_transcription_urls() {
        assert_eq!(
            normalize_transcriptions_url("https://api.groq.com/openai/v1").unwrap(),
            "https://api.groq.com/openai/v1/audio/transcriptions"
        );
        assert_eq!(
            normalize_transcriptions_url("https://api.openai.com/v1/").unwrap(),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(
            normalize_transcriptions_url("http://localhost:8080").unwrap(),
            "http://localhost:8080/v1/audio/transcriptions"
        );
        assert!(normalize_transcriptions_url("ftp://example.com").is_err());
    }

    #[test]
    fn encodes_valid_mono_16k_wav() {
        let samples = vec![0.0_f32, 0.5, -0.5, 1.5, -1.5];
        let wav = encode_pcm_to_wav(&samples).unwrap();
        let mut reader = hound::WavReader::new(Cursor::new(wav)).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().sample_rate, 16_000);
        let decoded: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
        assert_eq!(decoded[3], i16::MAX);
        assert_eq!(decoded[4], -i16::MAX);
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn merges_keyterms_deduped() {
        let merged = merge_keyterms("Handy, Groq,  ", &["groq".into(), "Spokenly".into()]);
        assert_eq!(merged, vec!["Handy", "Groq", "Spokenly"]);
    }

    #[test]
    fn resolves_provider_models_probe_urls() {
        assert_eq!(
            models_probe_url("cartesia", "https://api.cartesia.ai").unwrap(),
            "https://api.cartesia.ai/models"
        );
        assert_eq!(
            models_probe_url("fireworks", "https://audio-prod.api.fireworks.ai/v1").unwrap(),
            "https://api.fireworks.ai/inference/v1/models"
        );
        assert_eq!(
            models_probe_url("cohere", "https://api.cohere.com").unwrap(),
            "https://api.cohere.com/v1/models"
        );
        assert_eq!(
            models_probe_url("xai", "https://api.x.ai/v1").unwrap(),
            "https://api.x.ai/v1/models"
        );
        assert_eq!(
            models_probe_url("groq", "https://api.groq.com/openai/v1").unwrap(),
            "https://api.groq.com/openai/v1/models"
        );
    }

    #[test]
    fn builds_gemini_interactions_step_payload() {
        let opts = SttOptions {
            language: "en-US".into(),
            mode: "clean".into(),
            ..Default::default()
        };
        let p = build_gemini_payload("gemini-transcribe-1", "AAAA", &opts, &["Handy".into()]);
        assert_eq!(p["store"], json!(false));
        assert_eq!(p["input"][0]["type"], json!("audio"));
        assert!(p["input"][0].get("role").is_none());
        assert_eq!(
            p["generation_config"]["transcription_config"]["mode"]["type"],
            json!("smart")
        );
        assert_eq!(
            p["generation_config"]["transcription_config"]["custom_vocabulary"],
            json!(["Handy"])
        );
        assert_eq!(
            p["generation_config"]["transcription_config"]["language_codes"],
            json!(["en-US"])
        );
    }

    #[test]
    fn builds_assemblyai_sync_config_with_language_codes_and_keyterms() {
        let auto_opts = SttOptions {
            language: "auto".into(),
            ..Default::default()
        };
        assert!(build_assemblyai_sync_config(&auto_opts, &[]).is_none());

        let en_opts = SttOptions {
            language: "en".into(),
            ..Default::default()
        };
        let cfg = build_assemblyai_sync_config(&en_opts, &["Saystroke".into()]).unwrap();
        assert_eq!(cfg["language_codes"], json!(["en"]));
        assert_eq!(cfg["keyterms_prompt"], json!(["Saystroke"]));
    }

    #[test]
    fn forwards_language_for_alibaba_vercel_and_straico() {
        let opts = SttOptions {
            language: "en-IN".into(),
            ..Default::default()
        };
        let ali = build_alibaba_payload("qwen-audio-3.0-asr-flash", "data:audio/wav;base64,AA", &opts, &[]);
        assert_eq!(ali["parameters"]["asr_options"]["language"], json!("en"));

        let v_openai = build_vercel_payload("AAAA", "openai/gpt-transcribe", &opts);
        assert_eq!(v_openai["providerOptions"]["openai"]["language"], json!("en"));

        let v_el = build_vercel_payload("AAAA", "elevenlabs/scribe_v3", &opts);
        assert_eq!(v_el["providerOptions"]["elevenlabs"]["language_code"], json!("en-IN"));

        let v_google = build_vercel_payload("AAAA", "google/gemini-transcribe-1", &opts);
        assert_eq!(v_google["providerOptions"]["google"]["language_codes"], json!(["en-IN"]));

        assert_eq!(build_straico_message("auto"), "Transcribe the attached audio verbatim.");
        assert!(build_straico_message("en").contains("English (en)"));
    }

    #[test]
    fn encodes_deepgram_query_safely() {
        let client = Client::new();
        let req = client
            .post("https://api.deepgram.com/v1/listen")
            .query(&[
                ("model", "nova-3"),
                ("punctuate", "true"),
                ("smart_format", "true"),
                ("language", "en US"),
            ])
            .build()
            .unwrap();
        let q = req.url().query().unwrap_or_default();
        assert!(q.contains("model=nova-3"));
        assert!(q.contains("language=en+US") || q.contains("language=en%20US"));
    }

    #[test]
    fn localhost_check_parses_host_strictly() {
        assert!(is_localhost_url("http://localhost:8080/v1"));
        assert!(is_localhost_url("http://LOCALHOST:8080/v1"));
        assert!(is_localhost_url("http://stt.localhost/v1"));
        assert!(is_localhost_url("http://127.0.0.1:11434/v1"));
        assert!(is_localhost_url("http://127.0.0.2/v1"));
        assert!(is_localhost_url("http://[::1]:8080/v1"));
        assert!(!is_localhost_url("https://localhost.evil.com/v1"));
        assert!(!is_localhost_url("http://127.0.0.1.nip.io/v1"));
        assert!(!is_localhost_url("https://evil.com/?r=http://localhost"));
        assert!(!is_localhost_url("not a url"));
    }

    #[test]
    fn resolves_prewarm_origin_per_provider_and_mode() {
        let mk = |id: &str, url: &str| SttProvider {
            id: id.into(),
            label: id.into(),
            base_url: url.into(),
            allow_base_url_edit: false,
            default_model: String::new(),
            reusable_llm_provider_id: None,
        };
        assert_eq!(
            prewarm_url_for_provider(&mk("assemblyai", "https://api.assemblyai.com"), "sync").as_deref(),
            Some("https://sync.assemblyai.com/")
        );
        assert_eq!(
            prewarm_url_for_provider(&mk("assemblyai", "https://api.assemblyai.com"), "dictation").as_deref(),
            Some("https://dictation.assemblyai.com/")
        );
        assert_eq!(
            prewarm_url_for_provider(&mk("assemblyai", "https://api.assemblyai.com"), "batch").as_deref(),
            Some("https://api.assemblyai.com/")
        );
        assert_eq!(
            prewarm_url_for_provider(&mk("groq", "https://api.groq.com/openai/v1"), "").as_deref(),
            Some("https://api.groq.com/")
        );
        assert_eq!(
            prewarm_url_for_provider(&mk("custom", "http://localhost:8080/v1"), ""),
            None
        );
        assert_eq!(
            prewarm_url_for_provider(
                &mk(
                    "microsoft_foundry",
                    "https://Your-Resource.cognitiveservices.azure.com"
                ),
                ""
            ),
            None
        );
    }
}
