/**
 * Purpose: Keeping the in-memory log panel and the on-disk daily log files
 * in sync.
 * Responsibility: A bounded ring buffer for the UI plus append-only daily
 * files (`svn-update-assistant-YYYY-MM-DD.log`) under the app data dir,
 * pruned by the configured retention days.
 * Flow: `main.rs` calls `append` for every log line; the same timestamped
 * text is shown in the panel, written to today's file, and returned by
 * `text()` for Copy/Export. Failures to write files are reported to the
 * caller, never panics.
 */
use chrono::{Datelike, Duration, Local, NaiveDate};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Maximum number of lines kept in the in-memory panel buffer.
pub const MAX_PANEL_LINES: usize = 2000;

/// Prefix/suffix of the daily log files managed by this module.
const LOG_PREFIX: &str = "svn-update-assistant-";
const LOG_SUFFIX: &str = ".log";

/// Bounded panel buffer backed by append-only daily log files.
#[derive(Debug)]
pub struct LogStore {
    lines: VecDeque<String>,
    logs_dir: PathBuf,
    retention_days: u32,
    /// Date of the daily file currently being appended to; when the date
    /// rolls over, retention pruning runs again.
    current_file_date: Option<NaiveDate>,
}

impl LogStore {
    /// Creates a store writing daily files into `<data_dir>/logs` and prunes
    /// expired files immediately. Directory creation errors are ignored
    /// here because `append` reports write failures when they happen.
    pub fn new(data_dir: &Path, retention_days: u32) -> Self {
        let logs_dir = data_dir.join("logs");
        let _ = std::fs::create_dir_all(&logs_dir);
        let store = Self {
            lines: VecDeque::new(),
            logs_dir,
            retention_days,
            current_file_date: None,
        };
        store.prune_expired(Local::now().date_naive());
        store
    }

    /// Default data directory inside the OS data dir.
    pub fn default_data_dir() -> PathBuf {
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("svn-update-assistant")
    }

    /// Directory holding the daily log files.
    #[allow(dead_code)] // used by tests and diagnostics surface
    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    /// Appends one line to the panel buffer and to today's daily file.
    ///
    /// The stored line gets a `[YYYY-MM-DD HH:MM:SS]` timestamp prefix.
    /// Returns the stored line, or an error when the file write failed
    /// (the panel line is kept either way so the user still sees it).
    pub fn append(&mut self, message: &str) -> Result<String, String> {
        let now = Local::now();
        let stored = format!("[{}] {message}", now.format("%Y-%m-%d %H:%M:%S"));
        self.lines.push_back(stored.clone());
        while self.lines.len() > MAX_PANEL_LINES {
            self.lines.pop_front();
        }

        let today = now.date_naive();
        if self.current_file_date != Some(today) {
            self.prune_expired(today);
            self.current_file_date = Some(today);
        }

        let path = self.daily_file_path(today);
        let write_result = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| {
                use std::io::Write;
                writeln!(file, "{stored}")
            });
        match write_result {
            Ok(()) => Ok(stored),
            Err(err) => Err(format!("Log file write failed ({}): {err}", path.display())),
        }
    }

    /// Panel lines currently in memory, oldest first.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|line| line.as_str())
    }

    /// Number of lines currently in the panel buffer.
    #[allow(dead_code)] // used by tests
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether the panel buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Full panel text (what Copy/Export produce).
    pub fn text(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }

    /// Clears only the in-memory panel. Daily log files are kept on disk.
    pub fn clear_panel(&mut self) {
        self.lines.clear();
    }

    /// Updates the retention window and prunes expired files right away.
    pub fn set_retention_days(&mut self, retention_days: u32) {
        self.retention_days = retention_days;
        self.prune_expired(Local::now().date_naive());
    }

    /// Path of the daily log file for a given date.
    pub fn daily_file_path(&self, date: NaiveDate) -> PathBuf {
        self.logs_dir.join(format!(
            "{LOG_PREFIX}{:04}-{:02}-{:02}{LOG_SUFFIX}",
            date.year(),
            date.month(),
            date.day()
        ))
    }

    /// Deletes daily log files older than the retention window. Only files
    /// matching this app's naming scheme with a parseable date are touched.
    ///
    /// Returns the number of files removed.
    pub fn prune_expired(&self, today: NaiveDate) -> usize {
        let cutoff = today - Duration::days(self.retention_days as i64);
        let Ok(entries) = std::fs::read_dir(&self.logs_dir) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let Some(date) = parse_log_date(&entry.file_name().to_string_lossy()) else {
                continue;
            };
            if date < cutoff && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

/// Extracts the date from a daily log file name
/// (`svn-update-assistant-YYYY-MM-DD.log`). Returns `None` for other names.
fn parse_log_date(file_name: &str) -> Option<NaiveDate> {
    let stem = file_name
        .strip_prefix(LOG_PREFIX)?
        .strip_suffix(LOG_SUFFIX)?;
    NaiveDate::parse_from_str(stem, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn append_writes_same_text_to_panel_and_daily_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = LogStore::new(dir.path(), 30);

        store.append("first line").unwrap();
        store.append("second line").unwrap();

        let panel = store.text();
        assert!(panel.contains("first line"), "panel: {panel}");
        assert!(panel.contains("second line"), "panel: {panel}");

        let today = Local::now().date_naive();
        let file_text = std::fs::read_to_string(store.daily_file_path(today)).unwrap();
        // Every panel line must appear verbatim in the daily file.
        for line in panel.lines() {
            assert!(file_text.contains(line), "file missing line: {line}");
        }
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn panel_buffer_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = LogStore::new(dir.path(), 30);
        for i in 0..(MAX_PANEL_LINES + 5) {
            store.append(&format!("line {i}")).unwrap();
        }
        assert_eq!(store.len(), MAX_PANEL_LINES);
        // Oldest lines were dropped first.
        assert!(!store.text().contains("line 0\n"));
        assert!(store
            .text()
            .contains(&format!("line {}", MAX_PANEL_LINES + 4)));
    }

    #[test]
    fn clear_panel_keeps_daily_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = LogStore::new(dir.path(), 30);
        store.append("keep me on disk").unwrap();
        let path = store.daily_file_path(Local::now().date_naive());
        let on_disk = std::fs::read_to_string(&path).unwrap();

        store.clear_panel();
        assert!(store.is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), on_disk);
    }

    #[test]
    fn prune_removes_only_expired_own_log_files() {
        let dir = tempfile::tempdir().unwrap();
        let today = date(2026, 12, 11);
        let store = LogStore::new(dir.path(), 30);

        let expired = store.daily_file_path(date(2026, 10, 1));
        let boundary = store.daily_file_path(date(2026, 11, 11)); // exactly 30 days old
        let recent = store.daily_file_path(date(2026, 12, 10));
        let future = store.daily_file_path(date(2027, 1, 1));
        for path in [&expired, &boundary, &recent, &future] {
            std::fs::write(path, "x").unwrap();
        }
        // Files that must never be touched.
        let other = store.logs_dir().join("notes.txt");
        let malformed = store.logs_dir().join("svn-update-assistant-not-a-date.log");
        std::fs::write(&other, "x").unwrap();
        std::fs::write(&malformed, "x").unwrap();

        let removed = store.prune_expired(today);

        assert_eq!(
            removed, 1,
            "only the expired own log file should be removed"
        );
        assert!(!expired.exists());
        assert!(boundary.exists(), "file exactly retention-days old is kept");
        assert!(recent.exists());
        assert!(future.exists());
        assert!(other.exists());
        assert!(malformed.exists());
    }

    #[test]
    fn parse_log_date_accepts_only_own_daily_files() {
        assert_eq!(
            parse_log_date("svn-update-assistant-2026-12-11.log"),
            Some(date(2026, 12, 11))
        );
        assert_eq!(parse_log_date("other-2026-12-11.log"), None);
        assert_eq!(parse_log_date("svn-update-assistant-2026-13-40.log"), None);
        assert_eq!(parse_log_date("svn-update-assistant-2026-12-11.txt"), None);
    }

    #[test]
    fn append_reports_write_failure_instead_of_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = LogStore::new(dir.path(), 30);
        // Replace the logs directory with a plain file so writes fail.
        std::fs::remove_dir_all(store.logs_dir()).unwrap();
        std::fs::write(store.logs_dir(), "blocker").unwrap();

        let result = store.append("this cannot be written");
        assert!(result.is_err(), "expected a write error, got: {result:?}");
        // The panel still shows the line.
        assert!(store.text().contains("this cannot be written"));
    }
}
