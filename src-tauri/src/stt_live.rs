//! Real-time Cloud Speech-to-Text WebSocket streaming adapters.
//!
//! Feeds live 16 kHz mono PCM frames straight from `StreamRouter` to cloud
//! streaming APIs while the user speaks, emitting `StreamTextEvent` updates
//! so the floating Flow Bar displays real-time committed + tentative text:
//!
//! - **Google Gemini (`gemini-transcribe-live-1`)** via `BidiGenerateContent` WebSocket
//! - **Deepgram (`nova-3` / `nova-2`)** via `/v1/listen` streaming WebSocket
//!
//! If the live socket fails to connect, times out, or produces empty text,
//! `finalize()` returns `None` and `actions.rs` falls back seamlessly to the
//! existing batch HTTP upload (`transcribe_cloud_async`) with zero lost audio.

use crate::managers::transcription::{emit_stream_text, StreamPhase, StreamPhaseEvent};
use crate::settings::{AppSettings, SttMode};
use futures_util::{SinkExt, StreamExt};
use log::{debug, info, warn};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::Duration;
use tauri::AppHandle;
use tauri_specta::Event;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

const SAMPLE_RATE: u32 = 16_000;
const CHUNK_SAMPLES: usize = 1_600; // 100 ms at 16 kHz
const SETUP_TIMEOUT: Duration = Duration::from_secs(8);
const FINALIZE_DRAIN_TIMEOUT: Duration = Duration::from_millis(2_200);
const GEMINI_LIVE_WS_URL: &str =
    "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const GEMINI_LIVE_MODEL: &str = "gemini-transcribe-live-1";

/// Returns `true` when the active Cloud STT provider has a native WebSocket
/// streaming adapter supported by Handy's Flow Bar `Live` style.
pub fn supports_live_cloud_streaming(provider_id: &str) -> bool {
    matches!(provider_id, "gemini" | "deepgram")
}

/// Active live cloud streaming session attached to one recording.
pub struct CloudLiveSession {
    provider_id: String,
    frame_tx: tokio_mpsc::UnboundedSender<Vec<f32>>,
    stop_tx: Option<std_mpsc::Sender<()>>,
    result_rx: Option<std_mpsc::Receiver<Option<String>>>,
    cancelled: Arc<AtomicBool>,
}

impl CloudLiveSession {
    /// Start a live WebSocket streaming session for the configured Cloud STT provider.
    /// Returns `None` if the provider lacks live streaming or credentials are missing.
    pub fn start(
        app: AppHandle,
        settings: &AppSettings,
    ) -> Option<(Self, tokio_mpsc::UnboundedSender<Vec<f32>>)> {
        if settings.stt_mode != SttMode::Cloud {
            return None;
        }
        let provider = settings.active_stt_provider()?.clone();
        if !supports_live_cloud_streaming(&provider.id) {
            return None;
        }
        let api_key = settings
            .stt_api_keys
            .get(&provider.id)
            .cloned()
            .unwrap_or_default()
            .trim()
            .to_string();
        if api_key.is_empty() {
            return None;
        }

        let model = settings.active_stt_model();
        let language = settings.active_stt_language(&provider.id);
        let mode = settings
            .stt_provider_modes
            .get(&provider.id)
            .cloned()
            .unwrap_or_default();
        let custom_words = settings.custom_words.clone();
        let keyterms = settings
            .stt_provider_keyterms
            .get(&provider.id)
            .cloned()
            .unwrap_or_default();

        let (frame_tx, frame_rx) = tokio_mpsc::unbounded_channel::<Vec<f32>>();
        let (stop_tx, stop_rx) = std_mpsc::channel::<()>();
        let (result_tx, result_rx) = std_mpsc::channel::<Option<String>>();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_bg = Arc::clone(&cancelled);
        let provider_id = provider.id.clone();
        let provider_for_task = provider.id.clone();

        // Clear any previous live transcript immediately so the Flow Bar starts clean.
        emit_stream_text(&app, "", "");
        let _ = StreamPhaseEvent {
            phase: StreamPhase::Listening,
            kind: None,
        }
        .emit(&app);

        tauri::async_runtime::spawn(async move {
            let outcome = match provider_for_task.as_str() {
                "gemini" => {
                    run_gemini_live(
                        app,
                        api_key,
                        language,
                        mode,
                        keyterms,
                        custom_words,
                        frame_rx,
                        stop_rx,
                        cancelled_bg,
                    )
                    .await
                }
                "deepgram" => {
                    run_deepgram_live(
                        app,
                        api_key,
                        model,
                        language,
                        keyterms,
                        custom_words,
                        frame_rx,
                        stop_rx,
                        cancelled_bg,
                    )
                    .await
                }
                _ => Ok(None),
            };
            match outcome {
                Ok(text) => {
                    let _ = result_tx.send(text);
                }
                Err(e) => {
                    warn!("Cloud live stream ({provider_for_task}) failed, will fall back to batch: {e}");
                    let _ = result_tx.send(None);
                }
            }
        });

        let session = Self {
            provider_id,
            frame_tx: frame_tx.clone(),
            stop_tx: Some(stop_tx),
            result_rx: Some(result_rx),
            cancelled,
        };
        Some((session, frame_tx))
    }

    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    /// Close the socket immediately and discard any queued frames/text.
    pub fn cancel(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.stop_tx.take();
        self.result_rx.take();
    }

    /// Signal end-of-audio, wait briefly for trailing finalized transcript text,
    /// and return `Some(text)` when usable or `None` to fall back to batch HTTP.
    pub fn finalize(&mut self) -> Option<String> {
        let _ = self.frame_tx.is_closed();
        if let Some(stop_tx) = self.stop_tx.take() {
            let _ = stop_tx.send(());
        }
        let rx = self.result_rx.take()?;
        match rx.recv_timeout(FINALIZE_DRAIN_TIMEOUT + Duration::from_secs(2)) {
            Ok(Some(text)) if !text.trim().is_empty() => Some(text),
            Ok(Some(_)) | Ok(None) => None,
            Err(_) => {
                warn!("Cloud live stream ({}) finalize timed out", self.provider_id);
                self.cancelled.store(true, Ordering::Release);
                None
            }
        }
    }
}

impl Drop for CloudLiveSession {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

fn pcm_f32_to_le_i16(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let sample = (clamped * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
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
        out.push(if i + 1 < input.len() {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if i + 2 < input.len() {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
        i += 3;
    }
    out
}

fn merge_terms(keyterms_csv: &str, custom_words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in keyterms_csv
        .split(',')
        .chain(custom_words.iter().map(|s| s.as_str()))
    {
        let w = raw.trim();
        if !w.is_empty() && !out.iter().any(|e: &String| e.eq_ignore_ascii_case(w)) {
            out.push(w.to_string());
        }
    }
    out
}

fn clean_lang(lang: &str) -> Option<&str> {
    let t = lang.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(t)
    }
}

fn append_committed(committed: &mut String, piece: &str) {
    let t = piece.trim();
    if t.is_empty() {
        return;
    }
    if !committed.is_empty() && !committed.ends_with(' ') {
        committed.push(' ');
    }
    committed.push_str(t);
}

fn build_gemini_live_setup(
    language: &str,
    _mode: &str,
    keyterms: &[String],
) -> Value {
    let mut tx_cfg = serde_json::Map::new();
    if let Some(lang) = clean_lang(language) {
        tx_cfg.insert("languageCodes".into(), json!([lang]));
    }
    if !keyterms.is_empty() {
        tx_cfg.insert("customVocabulary".into(), json!(keyterms));
    }
    json!({
        "setup": {
            "model": format!("models/{GEMINI_LIVE_MODEL}"),
            "generationConfig": {
                "responseModalities": ["TEXT"]
            },
            "inputAudioTranscription": Value::Object(tx_cfg)
        }
    })
}

#[derive(Default, Debug, PartialEq, Eq)]
struct GeminiLiveDelta {
    setup_complete: bool,
    turn_complete: bool,
    interim: Option<String>,
    finalized: Option<String>,
}

fn parse_gemini_live_message(raw: &str) -> Option<GeminiLiveDelta> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let mut out = GeminiLiveDelta::default();
    if v.get("setupComplete").is_some() || v.get("setup_complete").is_some() {
        out.setup_complete = true;
    }
    if let Some(sc) = v.get("serverContent").or_else(|| v.get("server_content")) {
        if sc.get("turnComplete").and_then(|b| b.as_bool()) == Some(true)
            || sc.get("turn_complete").and_then(|b| b.as_bool()) == Some(true)
        {
            out.turn_complete = true;
        }
        if let Some(text) = sc
            .pointer("/interimInputTranscription/text")
            .or_else(|| sc.pointer("/interim_input_transcription/text"))
            .and_then(|t| t.as_str())
        {
            out.interim = Some(text.to_string());
        }
        if let Some(text) = sc
            .pointer("/inputTranscription/text")
            .or_else(|| sc.pointer("/input_transcription/text"))
            .and_then(|t| t.as_str())
        {
            out.finalized = Some(text.to_string());
        }
    }
    Some(out)
}

#[allow(clippy::too_many_arguments)]
async fn run_gemini_live(
    app: AppHandle,
    api_key: String,
    language: String,
    mode: String,
    keyterms_csv: String,
    custom_words: Vec<String>,
    mut frame_rx: tokio_mpsc::UnboundedReceiver<Vec<f32>>,
    stop_rx: std_mpsc::Receiver<()>,
    cancelled: Arc<AtomicBool>,
) -> anyhow::Result<Option<String>> {
    let mut req = GEMINI_LIVE_WS_URL.into_client_request()?;
    req.headers_mut()
        .insert("x-goog-api-key", HeaderValue::from_str(&api_key)?);

    let (ws, _) = tokio::time::timeout(SETUP_TIMEOUT, tokio_tungstenite::connect_async(req))
        .await
        .map_err(|_| anyhow::anyhow!("Gemini Live WebSocket connect timed out"))??;
    info!("Connected to Gemini Live WebSocket ({GEMINI_LIVE_MODEL})");

    let (mut sink, mut stream) = ws.split();
    let terms = merge_terms(&keyterms_csv, &custom_words);
    let setup_msg = build_gemini_live_setup(&language, &mode, &terms);
    sink.send(Message::Text(setup_msg.to_string().into())).await?;

    // Wait for `setupComplete` before pushing PCM audio (required by Gemini Live API).
    let setup_wait = tokio::time::timeout(SETUP_TIMEOUT, async {
        while let Some(msg) = stream.next().await {
            if cancelled.load(Ordering::Acquire) {
                return Ok::<bool, anyhow::Error>(false);
            }
            match msg? {
                Message::Text(txt) => {
                    if let Some(delta) = parse_gemini_live_message(&txt) {
                        if delta.setup_complete {
                            return Ok(true);
                        }
                    }
                }
                Message::Binary(bin) => {
                    if let Ok(txt) = std::str::from_utf8(&bin) {
                        if let Some(delta) = parse_gemini_live_message(txt) {
                            if delta.setup_complete {
                                return Ok(true);
                            }
                        }
                    }
                }
                Message::Close(frame) => {
                    anyhow::bail!("Gemini Live closed during setup: {frame:?}");
                }
                _ => {}
            }
        }
        anyhow::bail!("Gemini Live stream ended before setupComplete")
    })
    .await
    .map_err(|_| anyhow::anyhow!("Gemini Live setupComplete timed out"))??;

    if !setup_wait || cancelled.load(Ordering::Acquire) {
        let _ = sink.close().await;
        return Ok(None);
    }

    let mut committed = String::new();
    let mut tentative = String::new();
    let mut pcm_buf: Vec<f32> = Vec::with_capacity(CHUNK_SAMPLES * 2);
    let mut stop_sent = false;
    let mut stop_deadline: Option<tokio::time::Instant> = None;

    'send_loop: loop {
        if cancelled.load(Ordering::Acquire) {
            let _ = sink.close().await;
            return Ok(None);
        }

        if !stop_sent && stop_rx.try_recv().is_ok() {
            stop_sent = true;
            // Drain any remaining queued audio frames before closing input stream.
            while let Ok(frame) = frame_rx.try_recv() {
                pcm_buf.extend_from_slice(&frame);
            }
            if !pcm_buf.is_empty() {
                let b64 = base64_encode(&pcm_f32_to_le_i16(&pcm_buf));
                pcm_buf.clear();
                let audio_msg = json!({
                    "realtimeInput": {
                        "audio": {
                            "mimeType": format!("audio/pcm;rate={SAMPLE_RATE}"),
                            "data": b64
                        }
                    }
                });
                let _ = sink.send(Message::Text(audio_msg.to_string().into())).await;
            }
            let end_msg = json!({ "realtimeInput": { "audioStreamEnd": true } });
            let _ = sink.send(Message::Text(end_msg.to_string().into())).await;
            stop_deadline = Some(tokio::time::Instant::now() + FINALIZE_DRAIN_TIMEOUT);
        }

        let wait_dur = if let Some(deadline) = stop_deadline {
            let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
            if rem.is_zero() {
                break;
            }
            rem.min(Duration::from_millis(60))
        } else {
            Duration::from_millis(30)
        };

        tokio::select! {
            maybe_frame = frame_rx.recv(), if !stop_sent => {
                if let Some(frame) = maybe_frame {
                    pcm_buf.extend_from_slice(&frame);
                    while pcm_buf.len() >= CHUNK_SAMPLES {
                        let chunk: Vec<f32> = pcm_buf.drain(..CHUNK_SAMPLES).collect();
                        let b64 = base64_encode(&pcm_f32_to_le_i16(&chunk));
                        let audio_msg = json!({
                            "realtimeInput": {
                                "audio": {
                                    "mimeType": format!("audio/pcm;rate={SAMPLE_RATE}"),
                                    "data": b64
                                }
                            }
                        });
                        if let Err(e) = sink.send(Message::Text(audio_msg.to_string().into())).await {
                            warn!("Gemini Live audio send failed: {e}");
                            break 'send_loop;
                        }
                    }
                }
            }
            maybe_msg = stream.next() => {
                match maybe_msg {
                    Some(Ok(Message::Text(txt))) => {
                        if let Some(delta) = parse_gemini_live_message(&txt) {
                            let mut dirty = false;
                            if let Some(fin) = delta.finalized {
                                append_committed(&mut committed, &fin);
                                tentative.clear();
                                dirty = true;
                            }
                            if let Some(interim) = delta.interim {
                                tentative = interim;
                                dirty = true;
                            }
                            if dirty && !cancelled.load(Ordering::Acquire) {
                                emit_stream_text(&app, &committed, &tentative);
                            }
                            if stop_sent && delta.turn_complete {
                                break;
                            }
                        }
                    }
                    Some(Ok(Message::Binary(bin))) => {
                        if let Ok(txt) = std::str::from_utf8(&bin) {
                            if let Some(delta) = parse_gemini_live_message(txt) {
                                let mut dirty = false;
                                if let Some(fin) = delta.finalized {
                                    append_committed(&mut committed, &fin);
                                    tentative.clear();
                                    dirty = true;
                                }
                                if let Some(interim) = delta.interim {
                                    tentative = interim;
                                    dirty = true;
                                }
                                if dirty && !cancelled.load(Ordering::Acquire) {
                                    emit_stream_text(&app, &committed, &tentative);
                                }
                                if stop_sent && delta.turn_complete {
                                    break;
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        debug!("Gemini Live WS receive ended: {e}");
                        break;
                    }
                    _ => {}
                }
            }
            _ = tokio::time::sleep(wait_dur) => {}
        }
    }

    let _ = sink.close().await;
    if !tentative.trim().is_empty() {
        append_committed(&mut committed, &tentative);
    }
    let result = committed.trim().to_string();
    Ok((!result.is_empty()).then_some(result))
}

fn build_deepgram_ws_url(model: &str, language: &str, keyterms: &[String]) -> String {
    let eff_model = if model.trim().is_empty() { "nova-3" } else { model.trim() };
    let mut url = format!(
        "wss://api.deepgram.com/v1/listen?model={}&encoding=linear16&sample_rate={SAMPLE_RATE}&channels=1&interim_results=true&punctuate=true&smart_format=true",
        url_encode_param(eff_model)
    );
    if let Some(lang) = clean_lang(language) {
        url.push_str(&format!("&language={}", url_encode_param(lang)));
    }
    for term in keyterms.iter().take(20) {
        url.push_str(&format!("&keyterm={}", url_encode_param(term)));
    }
    url
}

fn url_encode_param(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn parse_deepgram_live_message(raw: &str) -> Option<(String, bool)> {
    let v: Value = serde_json::from_str(raw).ok()?;
    if v.get("type").and_then(|t| t.as_str()) != Some("Results") {
        return None;
    }
    let transcript = v
        .pointer("/channel/alternatives/0/transcript")
        .and_then(|t| t.as_str())?
        .to_string();
    let is_final = v.get("is_final").and_then(|b| b.as_bool()).unwrap_or(false);
    Some((transcript, is_final))
}

#[allow(clippy::too_many_arguments)]
async fn run_deepgram_live(
    app: AppHandle,
    api_key: String,
    model: String,
    language: String,
    keyterms_csv: String,
    custom_words: Vec<String>,
    mut frame_rx: tokio_mpsc::UnboundedReceiver<Vec<f32>>,
    stop_rx: std_mpsc::Receiver<()>,
    cancelled: Arc<AtomicBool>,
) -> anyhow::Result<Option<String>> {
    let terms = merge_terms(&keyterms_csv, &custom_words);
    let url = build_deepgram_ws_url(&model, &language, &terms);
    let mut req = url.into_client_request()?;
    req.headers_mut().insert(
        "Authorization",
        HeaderValue::from_str(&format!("Token {api_key}"))?,
    );

    let (ws, _) = tokio::time::timeout(SETUP_TIMEOUT, tokio_tungstenite::connect_async(req))
        .await
        .map_err(|_| anyhow::anyhow!("Deepgram Live WebSocket connect timed out"))??;
    info!("Connected to Deepgram Live WebSocket");

    let (mut sink, mut stream) = ws.split();
    let mut committed = String::new();
    let mut tentative = String::new();
    let mut pcm_buf: Vec<f32> = Vec::with_capacity(CHUNK_SAMPLES * 2);
    let mut stop_sent = false;
    let mut stop_deadline: Option<tokio::time::Instant> = None;

    'send_loop: loop {
        if cancelled.load(Ordering::Acquire) {
            let _ = sink.close().await;
            return Ok(None);
        }

        if !stop_sent && stop_rx.try_recv().is_ok() {
            stop_sent = true;
            while let Ok(frame) = frame_rx.try_recv() {
                pcm_buf.extend_from_slice(&frame);
            }
            if !pcm_buf.is_empty() {
                let bytes = pcm_f32_to_le_i16(&pcm_buf);
                pcm_buf.clear();
                let _ = sink.send(Message::Binary(bytes.into())).await;
            }
            let _ = sink.send(Message::Text(r#"{"type":"Finalize"}"#.into())).await;
            let _ = sink.send(Message::Text(r#"{"type":"CloseStream"}"#.into())).await;
            stop_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(1_500));
        }

        let wait_dur = if let Some(deadline) = stop_deadline {
            let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
            if rem.is_zero() {
                break;
            }
            rem.min(Duration::from_millis(60))
        } else {
            Duration::from_millis(30)
        };

        tokio::select! {
            maybe_frame = frame_rx.recv(), if !stop_sent => {
                if let Some(frame) = maybe_frame {
                    pcm_buf.extend_from_slice(&frame);
                    while pcm_buf.len() >= CHUNK_SAMPLES {
                        let chunk: Vec<f32> = pcm_buf.drain(..CHUNK_SAMPLES).collect();
                        let bytes = pcm_f32_to_le_i16(&chunk);
                        if let Err(e) = sink.send(Message::Binary(bytes.into())).await {
                            warn!("Deepgram Live audio send failed: {e}");
                            break 'send_loop;
                        }
                    }
                }
            }
            maybe_msg = stream.next() => {
                match maybe_msg {
                    Some(Ok(Message::Text(txt))) => {
                        if let Some((text, is_final)) = parse_deepgram_live_message(&txt) {
                            let mut dirty = false;
                            if is_final {
                                if !text.trim().is_empty() {
                                    append_committed(&mut committed, &text);
                                    dirty = true;
                                }
                                if !tentative.is_empty() {
                                    tentative.clear();
                                    dirty = true;
                                }
                            } else if text != tentative {
                                tentative = text;
                                dirty = true;
                            }
                            if dirty && !cancelled.load(Ordering::Acquire) {
                                emit_stream_text(&app, &committed, &tentative);
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        debug!("Deepgram Live WS receive ended: {e}");
                        break;
                    }
                    _ => {}
                }
            }
            _ = tokio::time::sleep(wait_dur) => {}
        }
    }

    let _ = sink.close().await;
    if !tentative.trim().is_empty() {
        append_committed(&mut committed, &tentative);
    }
    let result = committed.trim().to_string();
    Ok((!result.is_empty()).then_some(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_gemini_and_deepgram_only() {
        assert!(supports_live_cloud_streaming("gemini"));
        assert!(supports_live_cloud_streaming("deepgram"));
        assert!(!supports_live_cloud_streaming("groq"));
        assert!(!supports_live_cloud_streaming("openai"));
    }

    #[test]
    fn parses_gemini_live_setup_interim_and_final() {
        let s = parse_gemini_live_message(r#"{"setupComplete":{}}"#).unwrap();
        assert!(s.setup_complete);

        let i = parse_gemini_live_message(
            r#"{"serverContent":{"interimInputTranscription":{"text":"hello wor"}}}"#,
        )
        .unwrap();
        assert_eq!(i.interim.as_deref(), Some("hello wor"));
        assert!(i.finalized.is_none());

        let f = parse_gemini_live_message(
            r#"{"serverContent":{"inputTranscription":{"text":"hello world"},"turnComplete":true}}"#,
        )
        .unwrap();
        assert_eq!(f.finalized.as_deref(), Some("hello world"));
        assert!(f.turn_complete);
    }

    #[test]
    fn parses_deepgram_live_results() {
        let r = parse_deepgram_live_message(
            r#"{"type":"Results","is_final":true,"channel":{"alternatives":[{"transcript":"hi there"}]}}"#,
        )
        .unwrap();
        assert_eq!(r, ("hi there".to_string(), true));
        assert!(parse_deepgram_live_message(r#"{"type":"Metadata"}"#).is_none());
    }

    #[test]
    fn builds_clean_gemini_setup_payload() {
        let v = build_gemini_live_setup("en-US", "clean", &["Handy".into()]);
        assert_eq!(v["setup"]["model"], "models/gemini-transcribe-live-1");
        assert_eq!(v["setup"]["inputAudioTranscription"]["languageCodes"][0], "en-US");
        assert_eq!(v["setup"]["inputAudioTranscription"]["customVocabulary"][0], "Handy");
    }

    #[test]
    fn encodes_deepgram_ws_url_safely() {
        let url = build_deepgram_ws_url("nova-3", "en", &["Wispr Flow".into()]);
        assert!(url.starts_with("wss://api.deepgram.com/v1/listen?model=nova-3"));
        assert!(url.contains("&language=en"));
        assert!(url.contains("&keyterm=Wispr%20Flow"));
    }
}
