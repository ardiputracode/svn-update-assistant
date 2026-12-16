/**
 * Purpose: Persisting every user setting of the GUI to a single JSON file.
 * Responsibility: Defining the config model (parent folders, per-project
 * enabled/label state, TortoiseProc path, notification mode, webhook, log
 * retention, Windows startup/tray options, app-update check option), loading
 * it at boot, and saving
 * it on every change.
 * Flow: `App` in main.rs owns an `AppConfig`; this module only converts it
 * to/from disk under the OS config directory. No UI dependencies.
 */
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Default install location of TortoiseProc.exe, matching `update-all-SVN.bat`.
pub const DEFAULT_TORTOISEPROC_PATH: &str = r"C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe";

/// How toast notifications are sent. Serialized as stable snake_case strings
/// so existing config files keep working across versions.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationMode {
    /// One toast for every finished project.
    Every,
    /// A toast only when a project fails or is cancelled.
    FailuresOnly,
    /// One summary toast at the end of a run.
    SummaryOnly,
    /// Failures during the run plus one summary at the end (default).
    #[default]
    FailuresAndSummary,
    /// Never show toasts.
    Off,
}

impl NotificationMode {
    /// All modes, used by the settings pick list.
    pub fn all() -> [Self; 5] {
        [
            Self::Every,
            Self::FailuresOnly,
            Self::SummaryOnly,
            Self::FailuresAndSummary,
            Self::Off,
        ]
    }

    /// Short label shown in the UI and used as the pick list text.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Every => "Every project",
            Self::FailuresOnly => "Failures only",
            Self::SummaryOnly => "Summary only",
            Self::FailuresAndSummary => "Failures + summary",
            Self::Off => "Off",
        }
    }
}

impl std::fmt::Display for NotificationMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Saved per-project preferences, keyed by the working-copy path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSettings {
    pub path: PathBuf,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Delivery format for webhook POSTs. Serialized as stable snake_case
/// strings so existing config files keep working across versions; configs
/// without the field default to `Generic`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebhookPlatform {
    /// POST the generic camelCase JSON payload (`src/webhook.rs`).
    #[default]
    Generic,
    /// POST a Discord webhook body (one embed per event).
    Discord,
}

impl WebhookPlatform {
    /// All platforms, used by the settings pick list.
    pub fn all() -> [Self; 2] {
        [Self::Generic, Self::Discord]
    }

    /// Short label shown in the UI and used as the pick list text.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Generic => "Generic webhook",
            Self::Discord => "Discord",
        }
    }

    /// Placeholder text for the webhook URL field for this platform.
    pub fn url_placeholder(&self) -> &'static str {
        match self {
            Self::Generic => "https://example.com/hook",
            Self::Discord => "https://discord.com/api/webhooks/...",
        }
    }
}

impl std::fmt::Display for WebhookPlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Generic webhook settings. The payload is built in `webhook.rs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookSettings {
    pub enabled: bool,
    #[serde(default)]
    pub platform: WebhookPlatform,
    #[serde(default)]
    pub url: String,
    /// Event names that trigger a POST: "project_finished" / "run_finished".
    pub events: Vec<String>,
    #[serde(default = "default_webhook_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_webhook_timeout_secs() -> u64 {
    5
}

impl Default for WebhookSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            platform: WebhookPlatform::default(),
            url: String::new(),
            events: vec!["project_finished".to_string(), "run_finished".to_string()],
            timeout_secs: default_webhook_timeout_secs(),
        }
    }
}

/// The complete persisted configuration (`config.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub parent_folders: Vec<PathBuf>,
    /// Individually added working-copy folders (added one by one via
    /// "Add Folder", as opposed to discovered through a parent folder).
    #[serde(default)]
    pub standalone_folders: Vec<PathBuf>,
    #[serde(default)]
    pub projects: Vec<ProjectSettings>,
    #[serde(default = "default_tortoiseproc_path")]
    pub tortoise_proc_path: PathBuf,
    #[serde(default)]
    pub notification_mode: NotificationMode,
    #[serde(default)]
    pub webhook: WebhookSettings,
    #[serde(default = "default_log_retention_days")]
    pub log_retention_days: u32,
    /// Registers the app in the per-user Windows Run key.
    #[serde(default)]
    pub auto_start: bool,
    /// Starts the app hidden in the system tray on a normal launch.
    #[serde(default)]
    pub start_minimized: bool,
    /// Hides the window to the tray instead of exiting on close.
    #[serde(default)]
    pub minimize_to_tray_on_close: bool,
    /// Runs an update for enabled projects 60 seconds after an autostart launch.
    #[serde(default)]
    pub auto_update_on_startup: bool,
    /// Checks GitHub Releases for a newer app version 10 seconds after every
    /// launch. Separate from `auto_update_on_startup` (the SVN projects).
    /// Defaults to true so legacy config files without the field check once.
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
}

fn default_true() -> bool {
    true
}

fn default_tortoiseproc_path() -> PathBuf {
    PathBuf::from(DEFAULT_TORTOISEPROC_PATH)
}

fn default_log_retention_days() -> u32 {
    30
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            parent_folders: Vec::new(),
            standalone_folders: Vec::new(),
            projects: Vec::new(),
            tortoise_proc_path: default_tortoiseproc_path(),
            notification_mode: NotificationMode::default(),
            webhook: WebhookSettings::default(),
            log_retention_days: default_log_retention_days(),
            auto_start: false,
            start_minimized: false,
            minimize_to_tray_on_close: false,
            auto_update_on_startup: false,
            auto_check_updates: true,
        }
    }
}

impl AppConfig {
    /// Path of `config.json` inside the OS config directory.
    pub fn default_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("svn-update-assistant").join("config.json")
    }

    /// Loads the config from `path`. A missing file yields the default
    /// config; a malformed file is an error so it is never silently wiped.
    pub fn load_from(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(contents) => {
                // Tolerate a UTF-8 BOM written by external editors.
                let contents = contents.strip_prefix('\u{feff}').unwrap_or(&contents);
                serde_json::from_str(contents)
                    .map_err(|err| format!("Invalid config {}: {err}", path.display()))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(format!("Cannot read {}: {err}", path.display())),
        }
    }

    /// Loads the config from the default OS config location.
    pub fn load() -> Result<Self, String> {
        Self::load_from(&Self::default_path())
    }

    /// Saves the config to `path`, creating parent directories first. The
    /// write goes through a temporary file + rename so a crash mid-save
    /// cannot corrupt the previous config.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("Cannot create {}: {err}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| format!("Cannot serialize config: {err}"))?;
        let tmp_path = path.with_extension("json.tmp");
        std::fs::write(&tmp_path, json.as_bytes())
            .map_err(|err| format!("Cannot write {}: {err}", tmp_path.display()))?;
        std::fs::rename(&tmp_path, path)
            .map_err(|err| format!("Cannot replace {}: {err}", path.display()))?;
        Ok(())
    }

    /// Returns the saved enabled flag for a project path (default: enabled).
    pub fn project_enabled(&self, path: &Path) -> bool {
        self.projects
            .iter()
            .find(|project| project.path == path)
            .map(|project| project.enabled)
            .unwrap_or(true)
    }

    /// Returns the saved custom label for a project path, if any.
    pub fn project_label(&self, path: &Path) -> Option<String> {
        self.projects
            .iter()
            .find(|project| project.path == path)
            .and_then(|project| project.label.clone())
    }

    /// Records the enabled flag for a project, creating the entry if needed.
    pub fn set_project_enabled(&mut self, path: &Path, enabled: bool) {
        if let Some(project) = self.projects.iter_mut().find(|p| p.path == path) {
            project.enabled = enabled;
        } else {
            self.projects.push(ProjectSettings {
                path: path.to_path_buf(),
                enabled,
                label: None,
            });
        }
    }

    /// Adds a parent folder if it is not already present.
    ///
    /// Returns `true` when the folder was newly added.
    pub fn add_parent_folder(&mut self, folder: &Path) -> bool {
        if self.parent_folders.iter().any(|p| p == folder) {
            false
        } else {
            self.parent_folders.push(folder.to_path_buf());
            true
        }
    }

    /// Adds a single working-copy folder if it is not already present.
    ///
    /// Returns `true` when the folder was newly added.
    pub fn add_standalone_folder(&mut self, folder: &Path) -> bool {
        if self.standalone_folders.iter().any(|p| p == folder) {
            false
        } else {
            self.standalone_folders.push(folder.to_path_buf());
            true
        }
    }

    /// Removes every saved project entry whose path is neither under a
    /// parent folder nor an individually added folder. Returns how many
    /// entries were dropped.
    pub fn prune_missing_projects(&mut self) -> usize {
        let parents: Vec<PathBuf> = self.parent_folders.clone();
        let standalone: Vec<PathBuf> = self.standalone_folders.clone();
        let before = self.projects.len();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        self.projects.retain(|project| {
            if !seen.insert(project.path.clone()) {
                return false;
            }
            standalone.contains(&project.path)
                || parents
                    .iter()
                    .any(|parent| project.path.starts_with(parent))
        });
        before - self.projects.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let config = AppConfig::default();
        assert!(config.parent_folders.is_empty());
        assert!(config.standalone_folders.is_empty());
        assert_eq!(
            config.tortoise_proc_path,
            PathBuf::from(DEFAULT_TORTOISEPROC_PATH)
        );
        assert_eq!(
            config.notification_mode,
            NotificationMode::FailuresAndSummary
        );
        assert!(!config.webhook.enabled);
        assert_eq!(config.webhook.platform, WebhookPlatform::Generic);
        assert_eq!(config.log_retention_days, 30);
        assert!(!config.auto_start);
        assert!(!config.start_minimized);
        assert!(!config.minimize_to_tray_on_close);
        assert!(!config.auto_update_on_startup);
        assert!(
            config.auto_check_updates,
            "app update auto-check defaults on"
        );
    }

    #[test]
    fn serde_round_trip_preserves_all_fields() {
        let mut config = AppConfig::default();
        config
            .parent_folders
            .push(PathBuf::from(r"D:\All Projects"));
        config
            .standalone_folders
            .push(PathBuf::from(r"E:\Single\Alpha"));
        config.tortoise_proc_path = PathBuf::from(r"D:\Tools\TortoiseProc.exe");
        config.notification_mode = NotificationMode::Every;
        config.webhook.enabled = true;
        config.webhook.platform = WebhookPlatform::Discord;
        config.webhook.url = "https://example.invalid/hook".to_string();
        config.webhook.events = vec!["run_finished".to_string()];
        config.webhook.timeout_secs = 9;
        config.log_retention_days = 7;
        config.auto_start = true;
        config.start_minimized = true;
        config.minimize_to_tray_on_close = true;
        config.auto_update_on_startup = true;
        config.auto_check_updates = false;
        config.set_project_enabled(Path::new(r"D:\All Projects\Alpha"), false);

        let json = serde_json::to_string_pretty(&config).unwrap();
        assert!(
            json.contains(r#""platform": "discord""#),
            "platform must serialize as stable snake_case: {json}"
        );
        let restored: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, restored);
    }

    #[test]
    fn legacy_json_with_missing_fields_loads_with_defaults() {
        let json = r#"{"parent_folders":["D:\\Projects"]}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.parent_folders, vec![PathBuf::from(r"D:\Projects")]);
        assert!(config.standalone_folders.is_empty());
        assert_eq!(
            config.tortoise_proc_path,
            PathBuf::from(DEFAULT_TORTOISEPROC_PATH)
        );
        assert_eq!(config.log_retention_days, 30);
        assert_eq!(config.webhook.timeout_secs, 5);
        assert!(!config.auto_start);
        assert!(!config.start_minimized);
        assert!(!config.minimize_to_tray_on_close);
        assert!(!config.auto_update_on_startup);
        assert!(
            config.auto_check_updates,
            "legacy files without the field must default to checking for updates"
        );
    }

    #[test]
    fn legacy_webhook_without_platform_defaults_to_generic() {
        // Config files written before the platform field existed must keep
        // sending the generic payload.
        let json = r#"{"webhook":{"enabled":true,"url":"https://example.com/hook","events":["run_finished"]}}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.webhook.platform, WebhookPlatform::Generic);
        assert_eq!(config.webhook.timeout_secs, 5);
    }

    #[test]
    fn load_tolerates_utf8_bom_from_external_editors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, "\u{feff}{\"parent_folders\":[]}").unwrap();
        let loaded = AppConfig::load_from(&path).unwrap();
        assert_eq!(loaded, AppConfig::default());
    }

    #[test]
    fn load_missing_file_returns_default_and_save_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.json");

        let loaded = AppConfig::load_from(&path).unwrap();
        assert_eq!(loaded, AppConfig::default());

        let mut config = AppConfig::default();
        config.add_parent_folder(Path::new(r"D:\All Projects"));
        config.notification_mode = NotificationMode::SummaryOnly;
        config.save_to(&path).unwrap();

        let reloaded = AppConfig::load_from(&path).unwrap();
        assert_eq!(reloaded, config);
    }

    #[test]
    fn notification_mode_labels_are_unique_and_used_for_display() {
        let labels: Vec<&str> = NotificationMode::all()
            .iter()
            .map(|mode| mode.label())
            .collect();
        let unique: std::collections::HashSet<&str> = labels.iter().copied().collect();
        assert_eq!(
            labels.len(),
            unique.len(),
            "labels must be unique: {labels:?}"
        );
        for mode in NotificationMode::all() {
            // Display is what the settings pick list renders.
            assert_eq!(mode.to_string(), mode.label());
        }
    }

    #[test]
    fn project_enabled_defaults_to_true_and_can_be_toggled() {
        let mut config = AppConfig::default();
        let path = Path::new(r"D:\All Projects\Alpha");
        assert!(config.project_enabled(path));

        config.set_project_enabled(path, false);
        assert!(!config.project_enabled(path));

        config.set_project_enabled(path, true);
        assert!(config.project_enabled(path));
        assert_eq!(config.projects.len(), 1);
    }

    #[test]
    fn duplicate_parent_folder_is_not_added_twice() {
        let mut config = AppConfig::default();
        assert!(config.add_parent_folder(Path::new(r"D:\All Projects")));
        assert!(!config.add_parent_folder(Path::new(r"D:\All Projects")));
        assert_eq!(config.parent_folders.len(), 1);
    }

    #[test]
    fn standalone_folder_add_and_prune_keeps_its_project() {
        let mut config = AppConfig::default();
        let single = Path::new(r"E:\Single\Alpha");
        assert!(config.add_standalone_folder(single));
        assert!(
            !config.add_standalone_folder(single),
            "duplicate must be rejected"
        );
        assert_eq!(config.standalone_folders.len(), 1);

        config.set_project_enabled(single, false);
        config.set_project_enabled(Path::new(r"D:\Elsewhere\Beta"), false);
        let removed = config.prune_missing_projects();
        assert_eq!(removed, 1, "only the unrelated project is pruned");
        assert!(!config.project_enabled(single));
    }

    #[test]
    fn prune_missing_projects_keeps_only_projects_under_parents() {
        let mut config = AppConfig::default();
        config.add_parent_folder(Path::new(r"D:\All Projects"));
        config.set_project_enabled(Path::new(r"D:\All Projects\Alpha"), false);
        config.set_project_enabled(Path::new(r"D:\Elsewhere\Beta"), false);
        // Duplicate entry for the same path must be dropped as well.
        config.projects.push(ProjectSettings {
            path: PathBuf::from(r"D:\All Projects\Alpha"),
            enabled: true,
            label: None,
        });

        let removed = config.prune_missing_projects();
        assert_eq!(removed, 2);
        assert_eq!(config.projects.len(), 1);
        assert!(!config.project_enabled(Path::new(r"D:\All Projects\Alpha")));
    }
}
