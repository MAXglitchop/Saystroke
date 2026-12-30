//! Portable mode support for Saystroke.
//!
//! When a file named `portable` exists next to the executable, all user data
//! (settings, models, recordings, database, logs) is stored in a `Data/`
//! directory alongside the executable instead of `%APPDATA%`.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tauri::Manager;

const PORTABLE_MARKER: &str = "Saystroke Portable Mode";
const LEGACY_PORTABLE_MARKER: &str = "Handy Portable Mode";
const MIGRATION_IN_PROGRESS_MARKER: &str = ".legacy_migration_in_progress";
const MIGRATION_COMPLETE_MARKER: &str = ".legacy_migration_complete";

static PORTABLE_DATA_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static PREVIOUS_HF_HOME: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Detect portable mode by looking for a `portable` marker file next to the exe.
/// Must be called once at startup before Tauri initializes.
pub fn init() {
    let previous_hf_home = std::env::var_os("HF_HOME").map(PathBuf::from);
    let _ = PREVIOUS_HF_HOME.set(previous_hf_home);

    PORTABLE_DATA_DIR.get_or_init(|| {
        let exe_path = std::env::current_exe().ok()?;
        let exe_dir = exe_path.parent()?;

        let marker_path = exe_dir.join("portable");
        let data_dir = exe_dir.join("Data");

        if detect_portable_mode(&marker_path, &data_dir) {
            if !data_dir.exists() {
                std::fs::create_dir_all(&data_dir).ok()?;
            }
            let hf_home = hugging_face_home(&data_dir);
            std::env::set_var("HF_HOME", &hf_home);
            eprintln!("[portable] data dir: {}", data_dir.display());
            eprintln!("[portable] Hugging Face home: {}", hf_home.display());
            Some(data_dir)
        } else {
            None
        }
    });
}

fn detect_portable_mode(marker_path: &Path, data_dir: &Path) -> bool {
    if is_valid_portable_marker(marker_path) {
        return true;
    }
    if is_empty_regular_file(marker_path) && data_dir.is_dir() {
        // Migration: v0.8.0 created an empty marker file. Only upgrade a
        // strictly empty regular file alongside an existing Data/ directory so
        // arbitrary non-matching content and symlinks are never overwritten.
        eprintln!("[portable] upgrading legacy empty marker to magic string");
        if let Err(e) = write_file_atomic(marker_path, PORTABLE_MARKER.as_bytes()) {
            eprintln!(
                "[portable] failed to upgrade legacy marker {}: {e}",
                marker_path.display()
            );
        }
        return true;
    }
    false
}

/// Return the Hugging Face home configured before portable mode redirected it.
///
/// Portable releases before v0.9.6 downloaded models to this location (or to
/// hf-hub's default cache when it is `None`). Keeping it lets the model manager
/// recognize those downloads after an upgrade without copying multi-gigabyte
/// files. New downloads never go here, but deleting a model removes its copies
/// here too, even though the cache may be shared with other applications.
pub fn previous_hf_home() -> Option<&'static PathBuf> {
    PREVIOUS_HF_HOME.get().and_then(|path| path.as_ref())
}

/// Keep hf-hub downloads inside the portable data directory. hf-hub appends
/// its own `hub` component to `HF_HOME` for model snapshots and blobs.
fn hugging_face_home(data_dir: &Path) -> PathBuf {
    data_dir.join("huggingface")
}

/// Returns `true` if running in portable mode.
pub fn is_portable() -> bool {
    PORTABLE_DATA_DIR.get().and_then(|v| v.as_ref()).is_some()
}

/// Get the portable data dir (if active). Does not require an AppHandle.
/// Returns `None` when not in portable mode.
pub fn data_dir() -> Option<&'static PathBuf> {
    PORTABLE_DATA_DIR.get().and_then(|v| v.as_ref())
}

/// Portable-aware replacement for `app.path().app_data_dir()`.
pub fn app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf, tauri::Error> {
    if let Some(dir) = data_dir() {
        Ok(dir.clone())
    } else {
        app.path().app_data_dir()
    }
}

/// Portable-aware replacement for `app.path().app_log_dir()`.
pub fn app_log_dir(app: &tauri::AppHandle) -> Result<PathBuf, tauri::Error> {
    if let Some(dir) = data_dir() {
        Ok(dir.join("logs"))
    } else {
        app.path().app_log_dir()
    }
}

/// Resolve a relative path against the app data directory (portable-aware).
/// Replaces `app.path().resolve(path, BaseDirectory::AppData)`.
pub fn resolve_app_data(app: &tauri::AppHandle, relative: &str) -> Result<PathBuf, tauri::Error> {
    Ok(app_data_dir(app)?.join(relative))
}

/// Get the path to use with `tauri-plugin-store`.
/// Returns an absolute path in portable mode (so the store plugin writes to
/// the portable Data dir) or the original relative path otherwise.
pub fn store_path(relative: &str) -> PathBuf {
    if let Some(dir) = data_dir() {
        dir.join(relative)
    } else {
        PathBuf::from(relative)
    }
}

/// Check if a marker file path contains the portable magic string.
/// Accepts both the current Saystroke marker and the legacy Handy marker.
fn is_valid_portable_marker(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .map(|s| {
            let trimmed = s.trim();
            trimmed.starts_with(PORTABLE_MARKER) || trimmed.starts_with(LEGACY_PORTABLE_MARKER)
        })
        .unwrap_or(false)
}

fn is_empty_regular_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    std::fs::read(path).is_ok_and(|bytes| bytes.is_empty())
}

fn exists_no_follow(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn is_dir_non_empty(path: &Path) -> std::io::Result<bool> {
    let mut entries = std::fs::read_dir(path)?;
    Ok(entries.next().is_some())
}

fn temp_path(dst: &Path) -> PathBuf {
    let mut name = dst.file_name().unwrap_or_default().to_os_string();
    name.push(".migration.tmp");
    dst.with_file_name(name)
}

fn write_file_atomic(dst: &Path, contents: &[u8]) -> std::io::Result<()> {
    let tmp = temp_path(dst);
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, dst)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn stage_file_copy(src: &Path, dst: &Path) -> std::io::Result<(PathBuf, u64)> {
    let tmp = temp_path(dst);
    let result = (|| {
        let mut reader = std::fs::File::open(src)?;
        let mut writer = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        let bytes = std::io::copy(&mut reader, &mut writer)?;
        writer.sync_all()?;
        Ok(bytes)
    })();
    match result {
        Ok(bytes) => Ok((tmp, bytes)),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn copy_file_atomic(src: &Path, dst: &Path) -> std::io::Result<u64> {
    let (tmp, bytes) = stage_file_copy(src, dst)?;
    if let Err(e) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(bytes)
}

enum ResolvedSource {
    SafeFile(PathBuf),
    SafeDir(PathBuf),
    Skip,
}

fn resolve_source_entry(src_path: &Path, file_type: &std::fs::FileType, old_root: &Path) -> ResolvedSource {
    if file_type.is_symlink() {
        let Ok(resolved) = std::fs::canonicalize(src_path) else {
            eprintln!("[migration] skipping broken symlink {}", src_path.display());
            return ResolvedSource::Skip;
        };
        if !resolved.starts_with(old_root) {
            eprintln!(
                "[migration] skipping symlink escaping legacy data dir: {} -> {}",
                src_path.display(),
                resolved.display()
            );
            return ResolvedSource::Skip;
        }
        let Ok(meta) = std::fs::metadata(&resolved) else {
            return ResolvedSource::Skip;
        };
        if meta.is_dir() {
            ResolvedSource::SafeDir(resolved)
        } else if meta.is_file() {
            ResolvedSource::SafeFile(resolved)
        } else {
            ResolvedSource::Skip
        }
    } else if file_type.is_dir() {
        let Ok(resolved) = std::fs::canonicalize(src_path) else {
            return ResolvedSource::Skip;
        };
        if !resolved.starts_with(old_root) {
            eprintln!(
                "[migration] skipping directory outside legacy data dir: {} -> {}",
                src_path.display(),
                resolved.display()
            );
            return ResolvedSource::Skip;
        }
        ResolvedSource::SafeDir(resolved)
    } else if file_type.is_file() {
        ResolvedSource::SafeFile(src_path.to_path_buf())
    } else {
        ResolvedSource::Skip
    }
}

#[derive(Default)]
struct DeferredRootEntries {
    settings: Option<PathBuf>,
    history_db: Option<SqliteSource>,
    history_wal: Option<SqliteSource>,
    history_shm: Option<SqliteSource>,
}

enum SqliteSource {
    Safe(PathBuf),
    Unsafe,
}

/// Resolve the OS user-data parent directory (`%APPDATA%` on Windows,
/// `~/Library/Application Support` on macOS, `$XDG_DATA_HOME` or `~/.local/share` on Linux).
fn os_data_root() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Library").join("Application Support"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".local").join("share"))
            })
    }
}

/// One-time copy migration from legacy `com.pais.handy` to `com.saystroke.app`.
///
/// Runs before Tauri initializes stores, databases, or logging. Copies settings,
/// API keys, `history.db` (paired with `-wal`/`-shm`), `stats.json`,
/// `recordings/`, and `models/` atomically without deleting the legacy folder
/// (kept intact as an automatic backup).
pub fn migrate_legacy_app_data_if_needed() {
    if is_portable() {
        return;
    }
    let Some(root) = os_data_root() else {
        return;
    };
    migrate_legacy_app_data_in(&root.join("com.pais.handy"), &root.join("com.saystroke.app"));
}

fn migrate_legacy_app_data_in(old_dir: &Path, new_dir: &Path) {
    if !old_dir.is_dir() {
        return;
    }
    let Ok(old_root) = std::fs::canonicalize(old_dir) else {
        eprintln!(
            "[migration] failed to canonicalize legacy dir {}",
            old_dir.display()
        );
        return;
    };

    let complete_marker = new_dir.join(MIGRATION_COMPLETE_MARKER);
    let in_progress_marker = new_dir.join(MIGRATION_IN_PROGRESS_MARKER);
    let settings_dst = new_dir.join("settings_store.json");

    if let Ok(meta) = std::fs::symlink_metadata(new_dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            eprintln!(
                "[migration] target {} is not a regular directory; skipping migration",
                new_dir.display()
            );
            return;
        }
        // Completion is gated on the final completion marker or settings_store.json
        // (written last), never on history.db or stats.json alone.
        if exists_no_follow(&complete_marker) || exists_no_follow(&settings_dst) {
            return;
        }
        if !exists_no_follow(&in_progress_marker) {
            match is_dir_non_empty(new_dir) {
                Ok(true) => {
                    eprintln!(
                        "[migration] target {} is non-empty without an in-progress migration marker; skipping to avoid overwriting existing data",
                        new_dir.display()
                    );
                    return;
                }
                Ok(false) => {}
                Err(e) => {
                    eprintln!("[migration] failed to inspect {}: {e}", new_dir.display());
                    return;
                }
            }
        }
    } else if let Err(e) = std::fs::create_dir_all(new_dir) {
        eprintln!("[migration] failed to create {}: {e}", new_dir.display());
        return;
    }

    if !exists_no_follow(&in_progress_marker) {
        if let Err(e) = write_file_atomic(&in_progress_marker, b"in-progress") {
            eprintln!(
                "[migration] failed to write in-progress marker {}: {e}",
                in_progress_marker.display()
            );
            return;
        }
    }

    let mut visited_dirs = HashSet::new();
    visited_dirs.insert(old_root.clone());
    let mut deferred = DeferredRootEntries::default();
    let mut errors = 0usize;
    let mut total = copy_dir_missing(
        old_dir,
        new_dir,
        true,
        &old_root,
        &mut visited_dirs,
        &mut deferred,
        &mut errors,
    );

    total += migrate_sqlite_bundle(new_dir, &deferred, &mut errors);

    // Defer settings_store.json and the completion marker until every other
    // file has copied cleanly so interrupted/partial migrations retry on next launch.
    if errors == 0 {
        if let Some(src_settings) = deferred.settings {
            if !exists_no_follow(&settings_dst) {
                match copy_file_atomic(&src_settings, &settings_dst) {
                    Ok(_) => total += 1,
                    Err(e) => {
                        errors += 1;
                        eprintln!(
                            "[migration] failed to copy {} -> {}: {e}",
                            src_settings.display(),
                            settings_dst.display()
                        );
                    }
                }
            }
        }
    }

    if errors == 0 {
        if let Err(e) = write_file_atomic(&complete_marker, b"complete") {
            eprintln!(
                "[migration] failed to write completion marker {}: {e}",
                complete_marker.display()
            );
            return;
        }
        let _ = std::fs::remove_file(&in_progress_marker);
        eprintln!(
            "[migration] migrated {total} file(s) from {} to {}",
            old_dir.display(),
            new_dir.display()
        );
    } else {
        eprintln!(
            "[migration] paused after {total} file(s) with {errors} error(s); will retry on next launch"
        );
    }
}

fn migrate_sqlite_bundle(
    new_dir: &Path,
    deferred: &DeferredRootEntries,
    errors: &mut usize,
) -> usize {
    let any_unsafe = matches!(deferred.history_db, Some(SqliteSource::Unsafe))
        || matches!(deferred.history_wal, Some(SqliteSource::Unsafe))
        || matches!(deferred.history_shm, Some(SqliteSource::Unsafe));
    if any_unsafe {
        eprintln!(
            "[migration] skipping history.db bundle because one or more SQLite files are unsafe symlinks"
        );
        return 0;
    }

    let src_db = match &deferred.history_db {
        Some(SqliteSource::Safe(p)) => Some(p),
        _ => None,
    };
    let src_wal = match &deferred.history_wal {
        Some(SqliteSource::Safe(p)) => Some(p),
        _ => None,
    };
    let src_shm = match &deferred.history_shm {
        Some(SqliteSource::Safe(p)) => Some(p),
        _ => None,
    };

    let Some(src_db) = src_db else {
        if src_wal.is_some() || src_shm.is_some() {
            eprintln!(
                "[migration] skipping orphaned history.db-wal/-shm without history.db"
            );
        }
        return 0;
    };

    let dst_db = new_dir.join("history.db");
    let dst_wal = new_dir.join("history.db-wal");
    let dst_shm = new_dir.join("history.db-shm");

    if exists_no_follow(&dst_db) {
        if src_wal.is_some() && !exists_no_follow(&dst_wal) {
            eprintln!(
                "[migration] skipping history.db-wal/-shm because destination history.db already exists without matching WAL"
            );
        }
        return 0;
    }

    let mut to_copy: Vec<(&Path, PathBuf)> = Vec::new();
    // Rename sidecars before history.db so dst_db only appears once its
    // matching -wal/-shm are already in place.
    if let Some(p) = src_shm {
        to_copy.push((p, dst_shm.clone()));
    }
    if let Some(p) = src_wal {
        to_copy.push((p, dst_wal.clone()));
    }
    to_copy.push((src_db, dst_db));

    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(to_copy.len());
    for (src, dst) in &to_copy {
        match stage_file_copy(src, dst) {
            Ok((tmp, _)) => staged.push((tmp, dst.clone())),
            Err(e) => {
                *errors += 1;
                eprintln!(
                    "[migration] failed to stage SQLite file {} -> {}: {e}",
                    src.display(),
                    dst.display()
                );
                for (tmp, _) in staged {
                    let _ = std::fs::remove_file(tmp);
                }
                return 0;
            }
        }
    }

    if src_wal.is_none() && exists_no_follow(&dst_wal) {
        let _ = std::fs::remove_file(&dst_wal);
    }
    if src_shm.is_none() && exists_no_follow(&dst_shm) {
        let _ = std::fs::remove_file(&dst_shm);
    }

    let mut copied = 0usize;
    let mut staged_iter = staged.into_iter();
    while let Some((tmp, dst)) = staged_iter.next() {
        match std::fs::rename(&tmp, &dst) {
            Ok(()) => copied += 1,
            Err(e) => {
                *errors += 1;
                eprintln!(
                    "[migration] failed to finalize SQLite file {} -> {}: {e}",
                    tmp.display(),
                    dst.display()
                );
                let _ = std::fs::remove_file(&tmp);
                for (rest_tmp, _) in staged_iter {
                    let _ = std::fs::remove_file(rest_tmp);
                }
                break;
            }
        }
    }
    copied
}

fn copy_dir_missing(
    src_dir: &Path,
    dst_dir: &Path,
    is_root: bool,
    old_root: &Path,
    visited_dirs: &mut HashSet<PathBuf>,
    deferred: &mut DeferredRootEntries,
    errors: &mut usize,
) -> usize {
    let entries = match std::fs::read_dir(src_dir) {
        Ok(entries) => entries,
        Err(e) => {
            *errors += 1;
            eprintln!("[migration] failed to read dir {}: {e}", src_dir.display());
            return 0;
        }
    };
    let mut copied = 0usize;
    for entry_res in entries {
        let entry = match entry_res {
            Ok(entry) => entry,
            Err(e) => {
                *errors += 1;
                eprintln!("[migration] failed to read entry in {}: {e}", src_dir.display());
                continue;
            }
        };
        let src_path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if is_root
            && matches!(
                name_str.as_ref(),
                "EBWebView"
                    | "webview"
                    | "logs"
                    | MIGRATION_IN_PROGRESS_MARKER
                    | MIGRATION_COMPLETE_MARKER
            )
        {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            *errors += 1;
            eprintln!("[migration] failed to stat {}", src_path.display());
            continue;
        };

        if is_root && matches!(name_str.as_ref(), "history.db" | "history.db-wal" | "history.db-shm")
        {
            let slot = match resolve_source_entry(&src_path, &file_type, old_root) {
                ResolvedSource::SafeFile(p) => SqliteSource::Safe(p),
                _ => SqliteSource::Unsafe,
            };
            match name_str.as_ref() {
                "history.db" => deferred.history_db = Some(slot),
                "history.db-wal" => deferred.history_wal = Some(slot),
                "history.db-shm" => deferred.history_shm = Some(slot),
                _ => unreachable!(),
            }
            continue;
        }

        let dst_path = dst_dir.join(&file_name);
        match resolve_source_entry(&src_path, &file_type, old_root) {
            ResolvedSource::Skip => continue,
            ResolvedSource::SafeDir(resolved_dir) => {
                if !visited_dirs.insert(resolved_dir.clone()) {
                    eprintln!(
                        "[migration] skipping already-visited directory {}",
                        src_path.display()
                    );
                    continue;
                }
                if let Ok(meta) = std::fs::symlink_metadata(&dst_path) {
                    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                        *errors += 1;
                        eprintln!(
                            "[migration] target {} exists and is not a regular directory",
                            dst_path.display()
                        );
                        continue;
                    }
                } else if let Err(e) = std::fs::create_dir_all(&dst_path) {
                    *errors += 1;
                    eprintln!("[migration] failed to create dir {}: {e}", dst_path.display());
                    continue;
                }
                copied += copy_dir_missing(
                    &resolved_dir,
                    &dst_path,
                    false,
                    old_root,
                    visited_dirs,
                    deferred,
                    errors,
                );
            }
            ResolvedSource::SafeFile(resolved_file) => {
                if is_root && name_str == "settings_store.json" {
                    deferred.settings = Some(resolved_file);
                    continue;
                }
                if !exists_no_follow(&dst_path) {
                    match copy_file_atomic(&resolved_file, &dst_path) {
                        Ok(_) => copied += 1,
                        Err(e) => {
                            *errors += 1;
                            eprintln!(
                                "[migration] failed to copy {} -> {}: {e}",
                                resolved_file.display(),
                                dst_path.display()
                            );
                        }
                    }
                }
            }
        }
    }
    copied
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_magic_string_enables_portable() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let mut f = std::fs::File::create(&marker).unwrap();
        write!(f, "Handy Portable Mode").unwrap();
        assert!(is_valid_portable_marker(&marker));
    }

    #[test]
    fn test_empty_file_does_not_enable_portable() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        std::fs::File::create(&marker).unwrap();
        assert!(!is_valid_portable_marker(&marker));
    }

    #[test]
    fn test_wrong_content_does_not_enable_portable() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let mut f = std::fs::File::create(&marker).unwrap();
        write!(f, "some other content").unwrap();
        assert!(!is_valid_portable_marker(&marker));
    }

    #[test]
    fn test_missing_file_does_not_enable_portable() {
        let path = Path::new("/nonexistent/portable");
        assert!(!is_valid_portable_marker(path));
    }

    #[test]
    fn test_legacy_empty_marker_without_data_dir_does_not_enable_portable() {
        // Empty marker alone (scoop scenario) — no Data/ dir → not portable
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let data = dir.path().join("Data");
        std::fs::File::create(&marker).unwrap();
        assert!(!detect_portable_mode(&marker, &data));
        assert_eq!(std::fs::read(&marker).unwrap(), b"");
    }

    #[test]
    fn test_magic_string_with_whitespace_enables_portable() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let mut f = std::fs::File::create(&marker).unwrap();
        write!(f, "  Handy Portable Mode\n").unwrap();
        assert!(is_valid_portable_marker(&marker));
    }

    #[test]
    fn test_saystroke_magic_string_enables_portable() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        std::fs::write(&marker, "Saystroke Portable Mode").unwrap();
        assert!(is_valid_portable_marker(&marker));
    }

    #[test]
    fn test_empty_marker_with_data_dir_upgrades_to_saystroke() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let data = dir.path().join("Data");
        std::fs::File::create(&marker).unwrap();
        std::fs::create_dir_all(&data).unwrap();

        assert!(detect_portable_mode(&marker, &data));
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "Saystroke Portable Mode"
        );
        assert!(!temp_path(&marker).exists());
    }

    #[test]
    fn test_non_empty_unknown_marker_with_data_dir_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let data = dir.path().join("Data");
        std::fs::write(&marker, "custom user note").unwrap();
        std::fs::create_dir_all(&data).unwrap();

        assert!(!detect_portable_mode(&marker, &data));
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "custom user note"
        );
    }

    #[test]
    fn test_empty_marker_with_data_file_not_dir_is_not_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("portable");
        let data = dir.path().join("Data");
        std::fs::File::create(&marker).unwrap();
        std::fs::write(&data, b"not a directory").unwrap();

        assert!(!detect_portable_mode(&marker, &data));
        assert_eq!(std::fs::read(&marker).unwrap(), b"");
    }

    #[test]
    fn test_copy_file_atomic_replaces_without_leaving_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.bin");
        let dst = dir.path().join("dst.bin");
        std::fs::write(&src, b"hello atomic").unwrap();

        let n = copy_file_atomic(&src, &dst).unwrap();
        assert_eq!(n, 12);
        assert_eq!(std::fs::read(&dst).unwrap(), b"hello atomic");
        assert!(!temp_path(&dst).exists());

        // Missing source fails cleanly and leaves no .migration.tmp behind.
        let missing = dir.path().join("missing.bin");
        let dst2 = dir.path().join("dst2.bin");
        assert!(copy_file_atomic(&missing, &dst2).is_err());
        assert!(!dst2.exists());
        assert!(!temp_path(&dst2).exists());
    }

    #[test]
    fn test_legacy_migration_copies_data_and_skips_if_initialized() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        std::fs::create_dir_all(old.join("models")).unwrap();
        std::fs::create_dir_all(old.join("logs")).unwrap();
        std::fs::write(old.join("settings_store.json"), b"{\"ok\":true}").unwrap();
        std::fs::write(old.join("history.db"), b"db").unwrap();
        std::fs::write(old.join("stats.json"), b"stats").unwrap();
        std::fs::write(old.join("models").join("m.bin"), b"model").unwrap();
        std::fs::write(old.join("logs").join("old.log"), b"log").unwrap();

        migrate_legacy_app_data_in(&old, &new);

        assert_eq!(
            std::fs::read(new.join("settings_store.json")).unwrap(),
            b"{\"ok\":true}"
        );
        assert_eq!(std::fs::read(new.join("history.db")).unwrap(), b"db");
        assert_eq!(std::fs::read(new.join("stats.json")).unwrap(), b"stats");
        assert_eq!(std::fs::read(new.join("models").join("m.bin")).unwrap(), b"model");
        assert!(!new.join("logs").exists());
        assert!(new.join(MIGRATION_COMPLETE_MARKER).exists());
        assert!(!new.join(MIGRATION_IN_PROGRESS_MARKER).exists());
        // Legacy folder remains untouched as backup
        assert!(old.join("settings_store.json").exists());

        // Subsequent runs must not overwrite existing new data
        std::fs::write(new.join("settings_store.json"), b"{\"updated\":true}").unwrap();
        migrate_legacy_app_data_in(&old, &new);
        assert_eq!(
            std::fs::read(new.join("settings_store.json")).unwrap(),
            b"{\"updated\":true}"
        );
    }

    #[test]
    fn test_legacy_migration_resumes_interrupted_in_progress_migration() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        std::fs::create_dir_all(old.join("models")).unwrap();
        std::fs::write(old.join("settings_store.json"), b"{\"migrated\":true}").unwrap();
        std::fs::write(old.join("history.db"), b"old-db").unwrap();
        std::fs::write(old.join("stats.json"), b"stats").unwrap();
        std::fs::write(old.join("models").join("m.bin"), b"complete-model").unwrap();

        // Simulate a prior migration interrupted after copying history.db and
        // while writing models/m.bin.migration.tmp (no settings_store.json yet).
        std::fs::create_dir_all(new.join("models")).unwrap();
        std::fs::write(new.join(MIGRATION_IN_PROGRESS_MARKER), b"in-progress").unwrap();
        std::fs::write(new.join("history.db"), b"existing-db").unwrap();
        std::fs::write(
            temp_path(&new.join("models").join("m.bin")),
            b"truncated",
        )
        .unwrap();

        migrate_legacy_app_data_in(&old, &new);

        assert_eq!(
            std::fs::read(new.join("history.db")).unwrap(),
            b"existing-db"
        );
        assert_eq!(
            std::fs::read(new.join("models").join("m.bin")).unwrap(),
            b"complete-model"
        );
        assert!(!temp_path(&new.join("models").join("m.bin")).exists());
        assert_eq!(std::fs::read(new.join("stats.json")).unwrap(), b"stats");
        assert_eq!(
            std::fs::read(new.join("settings_store.json")).unwrap(),
            b"{\"migrated\":true}"
        );
        assert!(new.join(MIGRATION_COMPLETE_MARKER).exists());
        assert!(!new.join(MIGRATION_IN_PROGRESS_MARKER).exists());
    }

    #[test]
    fn test_legacy_migration_skips_non_empty_target_without_marker() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("settings_store.json"), b"{\"old\":true}").unwrap();
        std::fs::write(old.join("stats.json"), b"old-stats").unwrap();
        // Existing non-empty target with history.db/stats.json but no marker
        // must not be merged into or overwritten unexpectedly.
        std::fs::write(new.join("history.db"), b"user-db").unwrap();
        std::fs::write(new.join("stats.json"), b"user-stats").unwrap();

        migrate_legacy_app_data_in(&old, &new);

        assert_eq!(std::fs::read(new.join("history.db")).unwrap(), b"user-db");
        assert_eq!(std::fs::read(new.join("stats.json")).unwrap(), b"user-stats");
        assert!(!new.join("settings_store.json").exists());
        assert!(!new.join(MIGRATION_COMPLETE_MARKER).exists());
    }

    #[test]
    fn test_legacy_migration_pairs_sqlite_wal_and_shm() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("history.db"), b"db-bytes").unwrap();
        std::fs::write(old.join("history.db-wal"), b"wal-bytes").unwrap();
        std::fs::write(old.join("history.db-shm"), b"shm-bytes").unwrap();
        std::fs::write(old.join("settings_store.json"), b"{}").unwrap();

        migrate_legacy_app_data_in(&old, &new);

        assert_eq!(std::fs::read(new.join("history.db")).unwrap(), b"db-bytes");
        assert_eq!(
            std::fs::read(new.join("history.db-wal")).unwrap(),
            b"wal-bytes"
        );
        assert_eq!(
            std::fs::read(new.join("history.db-shm")).unwrap(),
            b"shm-bytes"
        );
        assert!(!temp_path(&new.join("history.db")).exists());
        assert!(!temp_path(&new.join("history.db-wal")).exists());
        assert!(!temp_path(&new.join("history.db-shm")).exists());
    }

    #[test]
    fn test_legacy_migration_skips_orphaned_wal_without_db() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("history.db-wal"), b"orphan-wal").unwrap();
        std::fs::write(old.join("history.db-shm"), b"orphan-shm").unwrap();
        std::fs::write(old.join("settings_store.json"), b"{}").unwrap();

        migrate_legacy_app_data_in(&old, &new);

        assert!(!new.join("history.db").exists());
        assert!(!new.join("history.db-wal").exists());
        assert!(!new.join("history.db-shm").exists());
        assert!(new.join("settings_store.json").exists());
        assert!(new.join(MIGRATION_COMPLETE_MARKER).exists());
    }

    #[test]
    fn test_legacy_migration_skips_wal_mismatch_on_resume() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("history.db"), b"old-db").unwrap();
        std::fs::write(old.join("history.db-wal"), b"old-wal").unwrap();
        std::fs::write(old.join("history.db-shm"), b"old-shm").unwrap();
        std::fs::write(old.join("settings_store.json"), b"{}").unwrap();
        std::fs::write(new.join(MIGRATION_IN_PROGRESS_MARKER), b"in-progress").unwrap();
        std::fs::write(new.join("history.db"), b"already-copied-db").unwrap();

        migrate_legacy_app_data_in(&old, &new);

        assert_eq!(
            std::fs::read(new.join("history.db")).unwrap(),
            b"already-copied-db"
        );
        assert!(!new.join("history.db-wal").exists());
        assert!(!new.join("history.db-shm").exists());
        assert!(new.join("settings_store.json").exists());
        assert!(new.join(MIGRATION_COMPLETE_MARKER).exists());
    }

    #[test]
    fn test_legacy_migration_skips_escaping_symlink() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("com.pais.handy");
        let new = root.path().join("com.saystroke.app");
        let outside = root.path().join("outside-secret.txt");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(&outside, b"secret").unwrap();
        std::fs::write(old.join("settings_store.json"), b"{}").unwrap();

        let link_path = old.join("escape.txt");
        #[cfg(unix)]
        let link_res = std::os::unix::fs::symlink(&outside, &link_path);
        #[cfg(windows)]
        let link_res = std::os::windows::fs::symlink_file(&outside, &link_path);
        if link_res.is_err() {
            // Non-elevated Windows without Developer Mode cannot create symlinks.
            return;
        }

        migrate_legacy_app_data_in(&old, &new);

        assert!(!new.join("escape.txt").exists());
        assert!(new.join("settings_store.json").exists());
        assert!(new.join(MIGRATION_COMPLETE_MARKER).exists());
    }

    #[test]
    fn test_hugging_face_home_is_inside_portable_data() {
        let data_dir = Path::new("portable-root").join("Data");

        assert_eq!(hugging_face_home(&data_dir), data_dir.join("huggingface"));
    }
}
