//! Privacy-safe persistent dictation statistics store (`stats.json`).
//!
//! Tracks **only** aggregate counters (word counts, speaking duration, dates,
//! and target app name/executable path for Top Apps). Never stores audio files
//! or transcript text, so the Home tracker keeps working even when **Don't save
//! history** is enabled or after **Clear All** wipes `history.db`.

use crate::managers::history::HistoryManager;
use chrono::{DateTime, Duration, Local, NaiveDate};
use log::{debug, error, warn};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager};

const STATS_FILE: &str = "stats.json";
const TYPING_BASELINE_WPM: f64 = 40.0;
const STATS_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DailyStat {
    pub words: u64,
    pub dictations: u64,
    pub speaking_secs: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AppStat {
    pub name: String,
    #[serde(default)]
    pub exe_path: String,
    pub words: u64,
    pub dictations: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DictationStatsStore {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub total_words: u64,
    #[serde(default)]
    pub total_speaking_secs: f64,
    #[serde(default)]
    pub total_dictations: u64,
    #[serde(default)]
    pub daily: BTreeMap<String, DailyStat>,
    #[serde(default)]
    pub apps: BTreeMap<String, AppStat>,
}

fn default_version() -> u32 {
    STATS_VERSION
}

impl Default for DictationStatsStore {
    fn default() -> Self {
        Self {
            version: STATS_VERSION,
            total_words: 0,
            total_speaking_secs: 0.0,
            total_dictations: 0,
            daily: BTreeMap::new(),
            apps: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ComputedHomeStats {
    pub total_words: u64,
    pub total_dictations: u64,
    pub pace_wpm: Option<f32>,
    pub pace_vs_typing: Option<f32>,
    pub typing_secs: f64,
    pub speaking_secs: f64,
    pub time_saved_secs: f64,
    pub week_time_saved_secs: f64,
    pub typing_minutes: f64,
    pub speaking_minutes: f64,
    pub time_saved_minutes: f64,
    pub week_time_saved_minutes: f64,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub top_apps: Vec<AppStat>,
    pub other_apps_count: usize,
    pub other_apps_words: u64,
}

impl DictationStatsStore {
    pub fn record(
        &mut self,
        date_key: &str,
        words: u64,
        speaking_secs: f64,
        app_name: Option<&str>,
        exe_path: Option<&str>,
    ) {
        if words == 0 {
            return;
        }
        let secs = if speaking_secs.is_finite() && speaking_secs > 0.2 {
            speaking_secs
        } else {
            (words as f64 / 2.2).max(0.5)
        };
        self.total_words = self.total_words.saturating_add(words);
        self.total_speaking_secs += secs;
        self.total_dictations = self.total_dictations.saturating_add(1);

        let day = self.daily.entry(date_key.to_string()).or_default();
        day.words = day.words.saturating_add(words);
        day.dictations = day.dictations.saturating_add(1);
        day.speaking_secs += secs;

        if let Some(raw_name) = app_name.map(str::trim).filter(|s| !s.is_empty()) {
            let exe = exe_path.map(str::trim).unwrap_or("");
            let key = if !exe.is_empty() {
                exe.to_ascii_lowercase()
            } else {
                raw_name.to_ascii_lowercase()
            };
            let entry = self.apps.entry(key).or_insert_with(|| AppStat {
                name: raw_name.to_string(),
                exe_path: exe.to_string(),
                words: 0,
                dictations: 0,
            });
            if entry.name.is_empty() {
                entry.name = raw_name.to_string();
            }
            if entry.exe_path.is_empty() && !exe.is_empty() {
                entry.exe_path = exe.to_string();
            }
            entry.words = entry.words.saturating_add(words);
            entry.dictations = entry.dictations.saturating_add(1);
        }
    }

    pub fn pace_wpm(&self) -> Option<f32> {
        if self.total_words == 0 || self.total_speaking_secs < 1.0 {
            return None;
        }
        let raw = self.total_words as f64 / (self.total_speaking_secs / 60.0);
        if raw.is_finite() {
            Some(raw.clamp(10.0, 260.0) as f32)
        } else {
            None
        }
    }

    pub fn compute(&self, today: NaiveDate) -> ComputedHomeStats {
        let pace_wpm = self.pace_wpm();
        let pace_vs_typing = pace_wpm.map(|wpm| wpm / TYPING_BASELINE_WPM as f32);
        let typing_minutes = self.total_words as f64 / TYPING_BASELINE_WPM;
        let speaking_minutes = self.total_speaking_secs / 60.0;
        let time_saved_minutes = (typing_minutes - speaking_minutes).max(0.0);
        let typing_secs = typing_minutes * 60.0;
        let speaking_secs = self.total_speaking_secs;
        let time_saved_secs = (typing_secs - speaking_secs).max(0.0);

        let mut week_words = 0u64;
        let mut week_secs = 0.0f64;
        for offset in 0..7i64 {
            let key = (today - Duration::days(offset))
                .format("%Y-%m-%d")
                .to_string();
            if let Some(d) = self.daily.get(&key) {
                week_words = week_words.saturating_add(d.words);
                week_secs += d.speaking_secs;
            }
        }
        let week_typing_secs = (week_words as f64 / TYPING_BASELINE_WPM) * 60.0;
        let week_time_saved_secs = (week_typing_secs - week_secs).max(0.0);
        let week_time_saved_minutes = week_time_saved_secs / 60.0;

        let (current_streak, longest_streak) = compute_streaks(&self.daily, today);

        let mut sorted_apps: Vec<AppStat> = self
            .apps
            .values()
            .filter(|a| a.words > 0)
            .cloned()
            .collect();
        sorted_apps.sort_by(|a, b| b.words.cmp(&a.words).then_with(|| a.name.cmp(&b.name)));

        let max_named = 4usize;
        let other_apps_count = sorted_apps.len().saturating_sub(max_named);
        let other_apps_words: u64 = sorted_apps
            .iter()
            .skip(max_named)
            .map(|a| a.words)
            .sum();
        let top_apps: Vec<AppStat> = sorted_apps.into_iter().take(max_named).collect();

        ComputedHomeStats {
            total_words: self.total_words,
            total_dictations: self.total_dictations,
            pace_wpm,
            pace_vs_typing,
            typing_secs,
            speaking_secs,
            time_saved_secs,
            week_time_saved_secs,
            typing_minutes,
            speaking_minutes,
            time_saved_minutes,
            week_time_saved_minutes,
            current_streak,
            longest_streak,
            top_apps,
            other_apps_count,
            other_apps_words,
        }
    }

    pub fn has_any_day(&self) -> bool {
        self.daily.values().any(|d| d.words > 0 || d.dictations > 0)
    }

    pub fn earliest_date(&self, fallback: NaiveDate) -> NaiveDate {
        self.daily
            .keys()
            .filter_map(|k| NaiveDate::parse_from_str(k, "%Y-%m-%d").ok())
            .min()
            .unwrap_or(fallback)
    }
}

pub fn compute_streaks(daily: &BTreeMap<String, DailyStat>, today: NaiveDate) -> (u32, u32) {
    let mut active: Vec<NaiveDate> = daily
        .iter()
        .filter(|(_, d)| d.words > 0 || d.dictations > 0)
        .filter_map(|(k, _)| NaiveDate::parse_from_str(k, "%Y-%m-%d").ok())
        .collect();
    if active.is_empty() {
        return (0, 0);
    }
    active.sort();
    active.dedup();
    let active_set: HashSet<NaiveDate> = active.iter().copied().collect();

    // Current streak stays alive if user dictated today or yesterday.
    let mut current = 0u32;
    let start = if active_set.contains(&today) {
        Some(today)
    } else if active_set.contains(&(today - Duration::days(1))) {
        Some(today - Duration::days(1))
    } else {
        None
    };
    if let Some(mut day) = start {
        while active_set.contains(&day) {
            current += 1;
            day -= Duration::days(1);
        }
    }

    // Longest streak across all recorded dates.
    let mut longest = 0u32;
    let mut run = 0u32;
    let mut prev: Option<NaiveDate> = None;
    for day in active {
        if prev.is_some_and(|p| (day - p).num_days() == 1) {
            run += 1;
        } else {
            run = 1;
        }
        longest = longest.max(run);
        prev = Some(day);
    }

    (current, longest)
}

fn stats_lock() -> &'static Mutex<Option<(PathBuf, DictationStatsStore, bool)>> {
    static STORE: OnceLock<Mutex<Option<(PathBuf, DictationStatsStore, bool)>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(None))
}

fn stats_path(app: &AppHandle) -> PathBuf {
    crate::portable::app_data_dir(app)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(STATS_FILE)
}

enum LoadResult {
    Loaded(DictationStatsStore),
    Missing,
    Corrupt,
    Unreadable,
}

fn read_store_from_disk(path: &Path) -> LoadResult {
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<DictationStatsStore>(&raw) {
            Ok(store) => LoadResult::Loaded(store),
            Err(e) => {
                warn!(
                    "Stats file {} is corrupt ({e}); backing up before reseeding",
                    path.display()
                );
                LoadResult::Corrupt
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => LoadResult::Missing,
        Err(e) => {
            error!("Failed to read stats file {}: {e}", path.display());
            LoadResult::Unreadable
        }
    }
}

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(STATS_FILE);
    path.with_file_name(format!("{file_name}.corrupt"))
}

fn backup_corrupt_stats(path: &Path) -> std::io::Result<PathBuf> {
    let backup = corrupt_backup_path(path);
    if backup.exists() {
        // Copy over an existing backup while `path` still exists so neither
        // copy is lost if writing the backup fails.
        fs::copy(path, &backup)?;
        if let Err(e) = fs::remove_file(path) {
            warn!(
                "Copied corrupt stats to {} but failed to remove {}: {e}",
                backup.display(),
                path.display()
            );
        }
    } else {
        fs::rename(path, &backup)?;
    }
    warn!("Backed up corrupt stats file to {}", backup.display());
    Ok(backup)
}

fn load_or_seed_at(
    path: &Path,
    seed: impl FnOnce() -> DictationStatsStore,
) -> (DictationStatsStore, bool) {
    match read_store_from_disk(path) {
        LoadResult::Loaded(existing) => (existing, true),
        LoadResult::Missing => {
            let seeded = seed();
            write_store_atomic(path, &seeded);
            (seeded, true)
        }
        LoadResult::Corrupt => match backup_corrupt_stats(path) {
            Ok(_) => {
                let seeded = seed();
                write_store_atomic(path, &seeded);
                (seeded, true)
            }
            Err(e) => {
                error!(
                    "Failed to back up corrupt stats file {}; leaving it untouched on disk: {e}",
                    path.display()
                );
                (seed(), false)
            }
        },
        LoadResult::Unreadable => {
            error!(
                "Stats file {} could not be read; leaving it untouched on disk",
                path.display()
            );
            (seed(), false)
        }
    }
}

fn write_store_atomic(path: &Path, store: &DictationStatsStore) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    match serde_json::to_string_pretty(store) {
        Ok(json) => {
            if let Err(e) = fs::write(&tmp, json) {
                warn!("Failed to write temp stats file: {e}");
                return;
            }
            if let Err(e) = fs::rename(&tmp, path) {
                // Windows rename fails if destination already exists on older FS layers.
                let _ = fs::remove_file(path);
                if let Err(e2) = fs::rename(&tmp, path) {
                    warn!("Failed to commit stats file ({e}; {e2})");
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
        Err(e) => warn!("Failed to serialize stats: {e}"),
    }
}

/// Seed aggregate counts from existing `history.db` rows once if `stats.json`
/// does not exist yet (keeps only numbers/dates — never audio or text).
fn seed_from_history(app: &AppHandle) -> DictationStatsStore {
    let mut store = DictationStatsStore::default();
    let Some(hm) = app.try_state::<std::sync::Arc<HistoryManager>>() else {
        return store;
    };
    let hm = hm.inner().clone();
    let mut cursor: Option<i64> = None;
    let mut more = true;
    while more {
        let Ok(page) = hm.get_history_entries_sync(cursor, Some(100)) else {
            break;
        };
        more = page.has_more;
        cursor = page.entries.last().map(|e| e.id);
        if page.entries.is_empty() {
            break;
        }
        for e in page.entries {
            let text = e
                .post_processed_text
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&e.transcription_text);
            let words = count_words(text);
            if words == 0 {
                continue;
            }
            let date_key = DateTime::from_timestamp(e.timestamp, 0)
                .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());
            // Derive exact WAV duration if the 16 kHz mono 16-bit file still exists.
            let secs = if !e.file_name.is_empty() {
                let p = hm.get_audio_file_path(&e.file_name);
                fs::metadata(&p)
                    .ok()
                    .map(|m| (m.len().saturating_sub(44)) as f64 / 32_000.0)
                    .filter(|s| *s >= 0.4)
                    .unwrap_or_else(|| (words as f64 / 2.2).max(1.0))
            } else {
                (words as f64 / 2.2).max(1.0)
            };
            store.record(&date_key, words, secs, None, None);
        }
    }
    debug!(
        "Seeded stats.json from history: {} words across {} dictations",
        store.total_words, store.total_dictations
    );
    store
}

fn ensure_loaded<'a>(
    guard: &'a mut Option<(PathBuf, DictationStatsStore, bool)>,
    app: &AppHandle,
) -> &'a mut (PathBuf, DictationStatsStore, bool) {
    if guard.is_none() {
        let path = stats_path(app);
        let (store, persist_allowed) = load_or_seed_at(&path, || seed_from_history(app));
        *guard = Some((path, store, persist_allowed));
    }
    guard.as_mut().expect("stats store initialized")
}

pub fn load_snapshot(app: &AppHandle) -> DictationStatsStore {
    let mut guard = stats_lock().lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut guard, app).1.clone()
}

pub fn record_dictation(
    app: &AppHandle,
    words: u64,
    speaking_secs: f64,
    app_name: Option<&str>,
    exe_path: Option<&str>,
) {
    if words == 0 {
        return;
    }
    let today_key = Local::now().format("%Y-%m-%d").to_string();
    let mut guard = stats_lock().lock().unwrap_or_else(|e| e.into_inner());
    let (path, store, persist_allowed) = ensure_loaded(&mut guard, app);
    store.record(&today_key, words, speaking_secs, app_name, exe_path);
    if *persist_allowed {
        write_store_atomic(path, store);
    }
}

pub fn format_duration_hm(total_minutes: f64) -> String {
    let mins = total_minutes.round().max(0.0) as u64;
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

/// Formats durations down to seconds when under 1 minute (so short sessions
/// immediately show e.g. `11s`, `17s`, `5s`), then `Xm`, then `Xh Ym`.
pub fn format_duration_smart(total_secs: f64) -> String {
    let rounded = total_secs.max(0.0).round() as u64;
    if rounded < 60 {
        return format!("{rounded}s");
    }
    format_duration_hm(rounded as f64 / 60.0)
}

/// Splits a duration into `(number, unit)` pairs for hero display.
pub fn split_duration_hero(total_secs: f64) -> Vec<(String, &'static str)> {
    let rounded = total_secs.max(0.0).round() as u64;
    if rounded < 60 {
        return vec![(rounded.to_string(), "s")];
    }
    let mins = (rounded as f64 / 60.0).round() as u64;
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 {
        vec![(h.to_string(), "h"), (m.to_string(), "m")]
    } else {
        vec![(m.to_string(), "m")]
    }
}

/// Counts words cleanly for both whitespace-delimited languages and unspaced
/// CJK / Thai scripts (each CJK ideograph/kana/hangul/Thai char counts as ~0.5 word).
pub fn count_words(text: &str) -> u64 {
    let mut words = 0u64;
    let mut unspaced_chars = 0u64;
    for token in text.split_whitespace() {
        let mut has_spaced = false;
        for ch in token.chars() {
            let c = ch as u32;
            let is_unspaced = matches!(
                c,
                0x3040..=0x30FF // Hiragana & Katakana
                | 0x3400..=0x9FFF // CJK Unified Ideographs & Extension A
                | 0xAC00..=0xD7AF // Hangul
                | 0x0E00..=0x0E7F // Thai
            );
            if is_unspaced {
                unspaced_chars += 1;
            } else if ch.is_alphanumeric() {
                has_spaced = true;
            }
        }
        if has_spaced {
            words += 1;
        }
    }
    words + (unspaced_chars + 1) / 2
}

pub fn format_number(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn day_level(words: u64) -> u8 {
    match words {
        0 => 0,
        1..=49 => 1,
        50..=199 => 2,
        200..=499 => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_totals_streaks_time_saved_and_top_apps_without_history() {
        let mut s = DictationStatsStore::default();
        s.record("2026-12-26", 80, 48.0, Some("VS Code"), Some("C:\\Code.exe"));
        s.record("2026-12-27", 120, 60.0, Some("VS Code"), Some("C:\\Code.exe"));
        s.record("2026-12-28", 100, 60.0, Some("Zen"), Some("C:\\Zen.exe"));
        s.record("2026-12-29", 180, 120.0, Some("Notepad"), Some("C:\\Notepad.exe"));
        s.record("2026-12-29", 10, 6.0, Some("App4"), None);
        s.record("2026-12-29", 5, 3.0, Some("App5"), None);
        s.record("2026-12-29", 5, 3.0, Some("App6"), None);

        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let c = s.compute(today);
        assert_eq!(c.total_words, 500);
        assert_eq!(c.total_dictations, 7);
        assert_eq!(c.current_streak, 4);
        assert_eq!(c.longest_streak, 4);
        assert!((c.pace_wpm.unwrap() - 100.0).abs() < 0.2);
        assert!((c.time_saved_minutes - 7.5).abs() < 0.01);
        assert_eq!(c.top_apps.len(), 4);
        assert_eq!(c.top_apps[0].name, "VS Code");
        assert_eq!(c.top_apps[0].words, 200);
        assert_eq!(c.other_apps_count, 2);
        assert_eq!(c.other_apps_words, 10);
    }

    #[test]
    fn streak_survives_until_next_day_and_tracks_longest() {
        let mut s = DictationStatsStore::default();
        s.record("2026-12-10", 50, 30.0, None, None);
        s.record("2026-12-11", 50, 30.0, None, None);
        s.record("2026-12-12", 50, 30.0, None, None);
        s.record("2026-12-28", 50, 30.0, None, None);
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let (cur, longest) = compute_streaks(&s.daily, today);
        assert_eq!(cur, 1);
        assert_eq!(longest, 3);
    }

    #[test]
    fn formats_numbers_and_durations_cleanly() {
        assert_eq!(format_number(6734), "6,734");
        assert_eq!(format_number(999), "999");
        assert_eq!(format_duration_hm(101.0), "1h 41m");
        assert_eq!(format_duration_hm(45.0), "45m");
        assert_eq!(format_duration_smart(0.0), "0s");
        assert_eq!(format_duration_smart(5.284), "5s");
        assert_eq!(format_duration_smart(11.216), "11s");
        assert_eq!(format_duration_smart(16.5), "17s");
        assert_eq!(format_duration_smart(59.4), "59s");
        assert_eq!(format_duration_smart(59.6), "1m");
        assert_eq!(format_duration_smart(6060.0), "1h 41m");
        assert_eq!(split_duration_hero(11.216), vec![("11".to_string(), "s")]);
        assert_eq!(split_duration_hero(6060.0), vec![("1".to_string(), "h"), ("41".to_string(), "m")]);
        assert_eq!(count_words("Hello world today"), 3);
        assert_eq!(count_words("你好世界"), 2);
        assert_eq!(count_words("Use 東京 server"), 3);
    }

    #[test]
    fn corrupt_stats_file_is_backed_up_before_reseeding() {
        let dir = std::env::temp_dir().join(format!(
            "saystroke-stats-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(STATS_FILE);
        let backup = corrupt_backup_path(&path);

        // Missing file seeds and writes cleanly without a backup.
        let (store, persist) = load_or_seed_at(&path, DictationStatsStore::default);
        assert!(persist);
        assert_eq!(store.total_words, 0);
        assert!(path.exists());
        assert!(!backup.exists());

        // Corrupt file is moved to stats.json.corrupt before writing reseeded data.
        fs::write(&path, "{not valid json").unwrap();
        let (store, persist) = load_or_seed_at(&path, || {
            let mut s = DictationStatsStore::default();
            s.record("2026-12-29", 10, 5.0, None, None);
            s
        });
        assert!(persist);
        assert_eq!(store.total_words, 10);
        assert_eq!(fs::read_to_string(&backup).unwrap(), "{not valid json");
        let reloaded: DictationStatsStore =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(reloaded.total_words, 10);

        // Corrupt file when stats.json.corrupt already exists updates backup safely.
        fs::write(&path, "second corrupt payload").unwrap();
        let (_, persist) = load_or_seed_at(&path, DictationStatsStore::default);
        assert!(persist);
        assert_eq!(
            fs::read_to_string(&backup).unwrap(),
            "second corrupt payload"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
