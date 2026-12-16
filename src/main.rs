// GUI subsystem: double-clicking the exe must open only the Iced window,
// never a console/terminal window. All diagnostics go to the in-app log
// panel and the daily log file instead of stdout/stderr. This inner
// attribute must stay at the very top (it cannot follow a doc comment).
#![windows_subsystem = "windows"]

/**
 * Purpose: The Iced GUI shell of SVN Update Assistant.
 * Responsibility: Owning all app state (config, scanned projects, log,
 * run/cancel state, settings fields), handling every `Message` in
 * `update`, and rendering the single-window layout in `view`: a header
 * with status/Stop, Projects/Settings tabs, then either the project
 * page (toolbar, parent folders, search/filter, project rows, and the
 * log panel below them) or the standalone Settings page.
 * Flow: `main` pre-loads the persisted config (`config.rs`) so the initial
 * window visibility is deterministic, then `boot` scans parent folders
 * (`scanner.rs`), prunes old logs (`log.rs`), creates the tray icon
 * (`tray.rs`), refreshes the autostart entry (`autostart.rs`) and the
 * recorded Windows install version (`updater.rs`), arms the startup
 * auto-update, and schedules the app update check.
 * Runs execute in `worker.rs`/`runner.rs` and stream
 * events back; toast (`notify.rs`) and webhook (`webhook.rs`) side effects
 * are fired from `update` as tasks so they never block the UI or abort a run.
 */
mod autostart;
mod config;
mod icon;
mod log;
mod notify;
mod runner;
mod scanner;
mod tray;
mod updater;
mod webhook;
mod worker;

use config::{AppConfig, NotificationMode, WebhookPlatform};
use iced::futures::SinkExt;
use iced::widget::{
    button, checkbox, column, container, pick_list, row, scrollable, text, text_input, Column,
    TextInput,
};
use iced::{window, Alignment, Color, Element, Font, Length, Right, Subscription, Task, Theme};
use runner::{ProjectStatus, ProjectTask, RunRequest, WorkerEvent};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Delay before an autostart launch runs the enabled projects.
const AUTO_UPDATE_DELAY: Duration = Duration::from_secs(60);

/// Delay after every launch before checking GitHub Releases for a new app
/// version (only when `auto_check_updates` is on).
const APP_UPDATE_CHECK_DELAY: Duration = Duration::from_secs(10);

/// Whether installing a downloaded app update must be refused right now:
/// while an SVN update run is active, while quitting, while another app
/// update operation is busy, or when no update is available.
fn app_update_install_blocked(
    is_running: bool,
    pending_quit: bool,
    update_busy: bool,
    has_update: bool,
) -> bool {
    is_running || pending_quit || update_busy || !has_update
}

/// Facts captured before the Iced application is built.
#[derive(Debug, Clone, Copy, Default)]
struct LaunchOptions {
    /// Windows autostart launched the app (`--minimized` was passed).
    autostart_launch: bool,
    /// The initial window starts hidden (autostart or `start_minimized`).
    start_hidden: bool,
}

/// What a user close request (X) does in the current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseBehavior {
    HideToTray,
    Exit,
}

/// Picks the close behavior from tray availability and the user setting.
fn close_behavior(tray_active: bool, minimize_to_tray_on_close: bool) -> CloseBehavior {
    if tray_active && minimize_to_tray_on_close {
        CloseBehavior::HideToTray
    } else {
        CloseBehavior::Exit
    }
}

/// Top-level page shown below the header tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    /// Folders, project table, and the log panel below the table.
    #[default]
    Projects,
    /// Settings only; the log panel is not shown here.
    Settings,
}

/// Starts the GUI. The config is loaded before Iced builds the window so an
/// autostart (`--minimized`) or start-minimized launch can be created hidden;
/// the same facts are passed into `App::boot` for the tray and auto-update.
pub fn main() -> iced::Result {
    let (config, load_error) = match AppConfig::load() {
        Ok(config) => (config, None),
        Err(err) => (AppConfig::default(), Some(err)),
    };
    let autostart_launch = std::env::args().any(|arg| arg == "--minimized");
    let start_hidden = autostart_launch || config.start_minimized;
    let launch = LaunchOptions {
        autostart_launch,
        start_hidden,
    };
    // Custom window/taskbar icon from the embedded brand icon; a decode
    // failure falls back to the platform default icon.
    let window_icon = icon::decode_ico_rgba(icon::ICON_BYTES)
        .ok()
        .and_then(|(rgba, width, height)| window::icon::from_rgba(rgba, width, height).ok());
    let window_settings = window::Settings {
        size: iced::Size::new(1150.0, 760.0),
        visible: !start_hidden,
        icon: window_icon,
        // Close requests are handled by `subscription`/`update` so the app
        // can hide to the tray or cancel a run before exiting.
        exit_on_close_request: false,
        ..window::Settings::default()
    };

    iced::application(
        move || App::boot(config.clone(), load_error.clone(), launch),
        App::update,
        App::view,
    )
    .title("SVN Update Assistant")
    .window(window_settings)
    .theme(Theme::Dark)
    // Native Windows UI font: much sharper than the generic fallback
    // fontdb picks, especially at the small sizes used in lists/logs.
    .default_font(Font::with_name("Segoe UI"))
    .subscription(App::subscription)
    .run()
}

/// Live status of one project row in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowStatus {
    Idle,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

impl RowStatus {
    fn from_project_status(status: ProjectStatus) -> Self {
        match status {
            ProjectStatus::Succeeded => RowStatus::Succeeded,
            ProjectStatus::Failed => RowStatus::Failed,
            ProjectStatus::Cancelled => RowStatus::Cancelled,
            ProjectStatus::Skipped => RowStatus::Skipped,
        }
    }

    /// Text shown in the status column, e.g. `✓ Succeeded`.
    fn display(&self) -> String {
        match self {
            RowStatus::Idle => "○ Idle".to_string(),
            RowStatus::Running => "▶ Running".to_string(),
            RowStatus::Succeeded => {
                format!("{} Succeeded", ProjectStatus::Succeeded.symbol())
            }
            RowStatus::Failed => format!("{} Failed", ProjectStatus::Failed.symbol()),
            RowStatus::Cancelled => {
                format!("{} Cancelled", ProjectStatus::Cancelled.symbol())
            }
            RowStatus::Skipped => format!("{} Skipped", ProjectStatus::Skipped.symbol()),
        }
    }
}

/// One scanned working copy plus its persisted and runtime state.
#[derive(Debug, Clone)]
struct ProjectRow {
    name: String,
    path: PathBuf,
    enabled: bool,
    label: Option<String>,
    status: RowStatus,
    last_run: Option<String>,
    duration_ms: Option<u64>,
}

impl ProjectRow {
    /// Name shown in the list: the custom label when set, else folder name.
    fn display_name(&self) -> String {
        match &self.label {
            Some(label) if !label.trim().is_empty() => {
                format!("{label} ({})", self.name)
            }
            _ => self.name.clone(),
        }
    }
}

/// Filter applied to the project list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusFilter {
    All,
    Enabled,
    Disabled,
    Succeeded,
    Failed,
}

impl StatusFilter {
    fn all() -> [Self; 5] {
        [
            Self::All,
            Self::Enabled,
            Self::Disabled,
            Self::Succeeded,
            Self::Failed,
        ]
    }

    fn label(&self) -> &'static str {
        match self {
            Self::All => "All projects",
            Self::Enabled => "Enabled",
            Self::Disabled => "Disabled",
            Self::Succeeded => "Succeeded",
            Self::Failed => "Failed",
        }
    }

    fn matches(&self, row: &ProjectRow) -> bool {
        match self {
            StatusFilter::All => true,
            StatusFilter::Enabled => row.enabled,
            StatusFilter::Disabled => !row.enabled,
            StatusFilter::Succeeded => row.status == RowStatus::Succeeded,
            StatusFilter::Failed => {
                row.status == RowStatus::Failed || row.status == RowStatus::Cancelled
            }
        }
    }
}

impl std::fmt::Display for StatusFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Every event the UI can handle.
#[derive(Debug, Clone)]
enum Message {
    AddParentFolder,
    RemoveParentFolder(PathBuf),
    AddStandaloneFolder,
    RemoveStandaloneFolder(PathBuf),
    Rescan,
    ToggleProjectEnabled(PathBuf, bool),
    UpdateAll,
    UpdateSelected,
    UpdateSingle(PathBuf),
    Stop,
    PageSelected(Page),
    SearchChanged(String),
    StatusFilterChanged(StatusFilter),
    BrowseTortoisePath,
    TortoisePathChanged(String),
    TortoisePathSubmitted,
    NotificationModeChanged(NotificationMode),
    WebhookEnabledToggled(bool),
    WebhookPlatformChanged(WebhookPlatform),
    WebhookUrlChanged(String),
    WebhookUrlSubmitted,
    WebhookProjectToggled(bool),
    WebhookRunToggled(bool),
    AutoStartToggled(bool),
    StartMinimizedToggled(bool),
    MinimizeToTrayToggled(bool),
    AutoUpdateOnStartupToggled(bool),
    RetentionChanged(String),
    RetentionSubmitted,
    TestWebhook,
    CopyLog,
    ExportLog,
    ClearLog,
    StickToBottomToggled(bool),
    WindowIdDiscovered(Option<window::Id>),
    WindowCloseRequested(window::Id),
    TrayAction(tray::TrayAction),
    AutoUpdateDue,
    /// The 10-second post-launch app update check became due.
    AppUpdateCheckDue,
    /// Manual "Check now" in the Updates settings section.
    CheckUpdatesNow,
    /// Result of a GitHub Releases check (`updater::check_latest`).
    AppUpdateChecked(Result<Option<updater::UpdateInfo>, String>),
    /// User-confirmed install of the available app update.
    InstallAppUpdate,
    /// Result of downloading + verifying the update (`updater::download_verified`).
    AppUpdateDownloaded(Result<updater::DownloadedUpdate, String>),
    AutoCheckUpdatesToggled(bool),
    WorkerProgress(WorkerEvent),
    WorkerFinished(Result<(), String>),
    SideEffectDone(Result<String, String>),
}

/// Root application state, following Iced's Elm pattern.
struct App {
    config: AppConfig,
    config_path: PathBuf,
    projects: Vec<ProjectRow>,
    scan_errors: Vec<String>,
    search: String,
    status_filter: StatusFilter,
    /// Active top-level page (Projects table or Settings).
    page: Page,
    tortoise_path_text: String,
    webhook_url_text: String,
    webhook_project_events: bool,
    webhook_run_events: bool,
    retention_text: String,
    log_store: log::LogStore,
    is_running: bool,
    cancel_flag: Arc<AtomicBool>,
    run_trigger: String,
    stick_to_bottom: bool,
    status_message: String,
    /// Startup facts from `main` (autostart launch and hidden initial window).
    launch: LaunchOptions,
    /// Iced window handle once `window::latest()` resolves.
    window_id: Option<window::Id>,
    /// Live tray icon; `None` means the tray failed or is unsupported.
    tray: Option<tray::Tray>,
    /// A tray Quit was requested while an update is running.
    pending_quit: bool,
    /// The first close-to-tray hint is only logged once per session.
    tray_hint_shown: bool,
    /// The one-shot startup auto-update was already evaluated.
    auto_update_handled: bool,
    /// Newer app release found by the last check, if any.
    available_app_update: Option<updater::UpdateInfo>,
    /// An app update check or download is currently running.
    app_update_busy: bool,
    /// Human-readable app update status shown in Settings > Updates.
    app_update_status: String,
    /// Registry seam so tests can simulate success/failure without HKCU.
    autostart_sync: fn(bool) -> Result<(), String>,
}

impl App {
    /// Loads the persisted config, scans the configured parents, prepares the
    /// log store, and starts the tray/resident behavior. This is the Iced boot
    /// function; `main` pre-loads the config so the initial window visibility
    /// is deterministic.
    fn boot(
        config: AppConfig,
        load_error: Option<String>,
        launch: LaunchOptions,
    ) -> (Self, Task<Message>) {
        let config_path = AppConfig::default_path();
        let data_dir = log::LogStore::default_data_dir();
        let mut app = Self::new_with_startup(config, config_path, data_dir, launch);
        if let Some(err) = load_error {
            app.add_log(&format!("Could not load config: {err}"));
            app.add_log("Continuing with default settings.");
        }
        app.add_log("SVN Update Assistant started.");
        app.add_log(&format!(
            "{} parent folder(s), {} single folder(s), {} working copie(s) loaded",
            app.config.parent_folders.len(),
            app.config.standalone_folders.len(),
            app.projects.len()
        ));
        if !app.config.tortoise_proc_path.is_file() {
            app.add_log(&format!(
                "Warning: TortoiseProc.exe not found at: {}",
                app.config.tortoise_proc_path.display()
            ));
        }

        match tray::Tray::new() {
            Ok(tray) => {
                app.tray = Some(tray);
            }
            Err(err) => {
                // Without a tray, close requests must keep exiting the app.
                app.add_log(&format!(
                    "System tray unavailable ({err}); the window will not hide."
                ));
            }
        }

        // A moved exe leaves a stale Run value behind; rewrite it here so the
        // next logon starts the app from its current location.
        if app.config.auto_start {
            if let Err(err) = autostart::heal_if_enabled(true) {
                app.add_log(&format!(
                    "Could not refresh the Windows startup entry: {err}"
                ));
            }
        }

        // Copies that self-replaced before installer-managed updates left
        // the Windows install version at the install-time value; refresh it
        // for installer-managed copies (a no-op otherwise).
        match updater::sync_display_version() {
            Ok(true) => {
                app.add_log("Updated the Windows install version to match this release.");
            }
            Ok(false) => {}
            Err(err) => {
                app.add_log(&format!(
                    "Could not refresh the Windows install version: {err}"
                ));
            }
        }

        if launch.start_hidden {
            if launch.autostart_launch {
                app.add_log("Started minimized from Windows autostart.");
            } else {
                app.add_log("Started minimized in the system tray.");
            }
        }

        let mut tasks = vec![window::latest().map(Message::WindowIdDiscovered)];
        if launch.autostart_launch && app.config.auto_update_on_startup {
            app.add_log(&format!(
                "Startup auto-update scheduled in {} seconds.",
                AUTO_UPDATE_DELAY.as_secs()
            ));
            tasks.push(Task::perform(
                async move {
                    tokio::time::sleep(AUTO_UPDATE_DELAY).await;
                },
                |_| Message::AutoUpdateDue,
            ));
        }
        // The app update check runs after every launch (including autostart
        // launches) when enabled; it never installs anything by itself.
        if app.config.auto_check_updates {
            app.add_log(&format!(
                "App update check scheduled in {} seconds.",
                APP_UPDATE_CHECK_DELAY.as_secs()
            ));
            tasks.push(Task::perform(
                async move {
                    tokio::time::sleep(APP_UPDATE_CHECK_DELAY).await;
                },
                |_| Message::AppUpdateCheckDue,
            ));
        }
        (app, Task::batch(tasks))
    }

    /// Builds the app from explicit paths so tests can use temp folders.
    #[cfg(test)]
    fn new_with(config: AppConfig, config_path: PathBuf, data_dir: PathBuf) -> Self {
        Self::new_with_startup(config, config_path, data_dir, LaunchOptions::default())
    }

    /// Builds the app with explicit launch facts; shared by boot and tests.
    fn new_with_startup(
        config: AppConfig,
        config_path: PathBuf,
        data_dir: PathBuf,
        launch: LaunchOptions,
    ) -> Self {
        let retention_days = config.log_retention_days;
        let mut app = Self {
            tortoise_path_text: config.tortoise_proc_path.display().to_string(),
            webhook_url_text: config.webhook.url.clone(),
            webhook_project_events: config
                .webhook
                .events
                .iter()
                .any(|event| event == webhook::EVENT_PROJECT_FINISHED),
            webhook_run_events: config
                .webhook
                .events
                .iter()
                .any(|event| event == webhook::EVENT_RUN_FINISHED),
            retention_text: retention_days.to_string(),
            config,
            config_path,
            projects: Vec::new(),
            scan_errors: Vec::new(),
            search: String::new(),
            status_filter: StatusFilter::All,
            page: Page::default(),
            log_store: log::LogStore::new(&data_dir, retention_days),
            is_running: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            run_trigger: String::new(),
            stick_to_bottom: true,
            status_message: String::new(),
            launch,
            window_id: None,
            tray: None,
            pending_quit: false,
            tray_hint_shown: false,
            auto_update_handled: false,
            available_app_update: None,
            app_update_busy: false,
            app_update_status: "Not checked yet.".to_string(),
            autostart_sync: autostart::sync_enabled,
        };
        app.rescan_projects();
        app
    }

    /// Subscriptions for window close requests and tray actions.
    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![window::close_requests().map(Message::WindowCloseRequested)];
        if self.tray.is_some() {
            subscriptions.push(Subscription::run(tray_action_stream).map(Message::TrayAction));
        }
        Subscription::batch(subscriptions)
    }

    /// Hides the window in the tray and logs the one-time hint.
    fn hide_window(&mut self, id: window::Id) -> Task<Message> {
        if !self.tray_hint_shown {
            self.tray_hint_shown = true;
            self.add_log(
                "Minimized to the system tray. Use the tray icon to show or quit the app.",
            );
            self.status_message = "Running in the system tray.".to_string();
        }
        window::set_mode(id, window::Mode::Hidden)
    }

    /// Reopens and focuses the window from hidden/tray state.
    fn show_window(&mut self) -> Task<Message> {
        match self.window_id {
            Some(id) => Task::batch([
                window::set_mode(id, window::Mode::Windowed),
                window::gain_focus(id),
            ]),
            None => {
                self.add_log("The window is not ready yet; try the tray icon again.");
                Task::none()
            }
        }
    }

    /// Closes the app window, or exits when no window handle is known.
    fn close_window(&self) -> Task<Message> {
        match self.window_id {
            Some(id) => window::close(id),
            None => iced::exit(),
        }
    }

    /// Handles any real exit request. A running update is cancelled first and
    /// the app closes after `RunFinished` reports the final state.
    fn request_quit(&mut self) -> Task<Message> {
        if self.is_running {
            self.pending_quit = true;
            self.cancel_flag.store(true, Ordering::SeqCst);
            self.add_log("Quit requested; stopping the current update before exiting.");
            self.status_message = "Stopping before quit...".to_string();
            Task::none()
        } else {
            self.close_window()
        }
    }

    /// Rebuilds the project rows from a fresh scan, preserving runtime
    /// status/last-run info of rows that still exist.
    fn rescan_projects(&mut self) {
        self.config.prune_missing_projects();
        let previous: std::collections::HashMap<PathBuf, ProjectRow> = self
            .projects
            .drain(..)
            .map(|row| (row.path.clone(), row))
            .collect();

        let mut errors = Vec::new();
        let mut rows = Vec::new();
        // A folder can be reachable both through a parent scan and as an
        // individually added folder; keep only the first occurrence.
        let mut seen_paths: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        for outcome in
            scanner::scan_all(&self.config.parent_folders, &self.config.standalone_folders)
        {
            match outcome {
                scanner::ScanOutcome::Ok { projects, .. } => {
                    for path in projects {
                        if !seen_paths.insert(path.clone()) {
                            continue;
                        }
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        let old = previous.get(&path);
                        rows.push(ProjectRow {
                            enabled: self.config.project_enabled(&path),
                            label: self.config.project_label(&path),
                            status: old.map(|row| row.status).unwrap_or(RowStatus::Idle),
                            last_run: old.and_then(|row| row.last_run.clone()),
                            duration_ms: old.and_then(|row| row.duration_ms),
                            name,
                            path,
                        });
                    }
                }
                scanner::ScanOutcome::Error { message, .. } => errors.push(message),
            }
        }
        self.projects = rows;
        self.scan_errors = errors;
    }

    /// Appends one line to the panel + daily log file and surfaces write
    /// failures in the status line instead of panicking.
    fn add_log(&mut self, line: &str) {
        if let Err(err) = self.log_store.append(line) {
            self.status_message = err;
        }
    }

    /// Saves the config, reporting failures in the status line.
    fn persist(&mut self) {
        if let Err(err) = self.config.save_to(&self.config_path) {
            self.status_message = format!("Could not save settings: {err}");
        }
    }

    /// Projects currently visible under the search text and status filter.
    fn visible_projects(&self) -> Vec<&ProjectRow> {
        let query = self.search.trim().to_lowercase();
        self.projects
            .iter()
            .filter(|row| self.status_filter.matches(row))
            .filter(|row| {
                query.is_empty()
                    || row.name.to_lowercase().contains(&query)
                    || row.path.to_string_lossy().to_lowercase().contains(&query)
                    || row
                        .label
                        .as_deref()
                        .is_some_and(|label| label.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// Starts a run for the given targets after validating the executable.
    fn start_run(&mut self, targets: Vec<ProjectTask>, trigger: &str) -> Task<Message> {
        if self.is_running {
            return Task::none();
        }
        if !self.config.tortoise_proc_path.is_file() {
            let message = format!(
                "TortoiseProc.exe not found at: {}",
                self.config.tortoise_proc_path.display()
            );
            self.add_log(&message);
            self.status_message = message;
            return Task::none();
        }
        if targets.is_empty() {
            self.add_log("No projects to update (nothing enabled or visible).");
            self.status_message = "No projects to update.".to_string();
            return Task::none();
        }

        self.is_running = true;
        self.run_trigger = trigger.to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = cancel.clone();
        self.status_message = format!("Updating {} project(s)...", targets.len());
        self.add_log(&format!(
            "Update started for {} project(s) ({trigger}).",
            targets.len()
        ));

        let request = RunRequest {
            exe_path: self.config.tortoise_proc_path.clone(),
            projects: targets,
            trigger: trigger.to_string(),
        };
        Task::sip(
            worker::straw(request, cancel),
            Message::WorkerProgress,
            Message::WorkerFinished,
        )
    }

    /// Builds ProjectTasks from rows (display name + path).
    fn tasks_from(rows: &[&ProjectRow]) -> Vec<ProjectTask> {
        rows.iter()
            .map(|row| ProjectTask {
                name: row.display_name(),
                path: row.path.clone(),
            })
            .collect()
    }

    /// Handles the side effects (toast + webhook) of one finished project.
    fn project_side_effects(&self, event: &WorkerEvent) -> Task<Message> {
        let WorkerEvent::ProjectFinished {
            name,
            path,
            status,
            started_at,
            finished_at,
            duration_ms,
            ..
        } = event
        else {
            return Task::none();
        };
        let mode = self.config.notification_mode;
        let toast_needed = notify::should_notify_project(mode, *status);
        let payload = webhook::WebhookPayload::project_finished(
            name,
            &path.display().to_string(),
            *status,
            started_at.clone(),
            finished_at.clone(),
            *duration_ms,
            &self.run_trigger,
        );
        let webhook_needed =
            webhook::event_enabled(&self.config.webhook, webhook::EVENT_PROJECT_FINISHED);
        if !toast_needed && !webhook_needed {
            return Task::none();
        }
        let settings = self.config.webhook.clone();
        let name = name.clone();
        let status = *status;
        let duration_ms = *duration_ms;
        Task::perform(
            async move {
                let mut errors = Vec::new();
                let toast_result = notify::notify_project(mode, &name, status, duration_ms);
                if let Err(err) = toast_result {
                    errors.push(err);
                }
                if let Err(err) = webhook::send(&settings, &payload).await {
                    errors.push(err);
                }
                if errors.is_empty() {
                    Ok(format!("Notified for {name}"))
                } else {
                    Err(errors.join("; "))
                }
            },
            Message::SideEffectDone,
        )
    }

    /// Handles the side effects (summary toast + webhook) of a finished run.
    fn run_side_effects(&self, event: &WorkerEvent) -> Task<Message> {
        let WorkerEvent::RunFinished {
            summary,
            cancelled,
            started_at,
            finished_at,
            duration_ms,
        } = event
        else {
            return Task::none();
        };
        let mode = self.config.notification_mode;
        let toast_needed = notify::should_notify_summary(mode);
        let payload = webhook::WebhookPayload::run_finished(
            summary,
            *cancelled,
            started_at.clone(),
            finished_at.clone(),
            *duration_ms,
            &self.run_trigger,
        );
        let webhook_needed =
            webhook::event_enabled(&self.config.webhook, webhook::EVENT_RUN_FINISHED);
        if !toast_needed && !webhook_needed {
            return Task::none();
        }
        let settings = self.config.webhook.clone();
        let summary = *summary;
        Task::perform(
            async move {
                let mut errors = Vec::new();
                let toast_result = notify::notify_summary(
                    mode,
                    summary.succeeded,
                    summary.failed,
                    summary.cancelled,
                    summary.skipped,
                );
                if let Err(err) = toast_result {
                    errors.push(err);
                }
                if let Err(err) = webhook::send(&settings, &payload).await {
                    errors.push(err);
                }
                if errors.is_empty() {
                    Ok("Run notifications sent".to_string())
                } else {
                    Err(errors.join("; "))
                }
            },
            Message::SideEffectDone,
        )
    }

    /// Finds a row by path (paths are unique per scan of distinct parents;
    /// duplicates keep the first match).
    fn row_mut(&mut self, path: &Path) -> Option<&mut ProjectRow> {
        self.projects.iter_mut().find(|row| row.path == path)
    }

    /// Starts a GitHub Releases check unless one is already running.
    fn start_app_update_check(&mut self) -> Task<Message> {
        if self.app_update_busy {
            return Task::none();
        }
        self.app_update_busy = true;
        self.app_update_status = "Checking for updates...".to_string();
        Task::perform(updater::check_latest(), Message::AppUpdateChecked)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AddParentFolder => {
                if self.is_running {
                    return Task::none();
                }
                // Native dialog on the UI thread; it is modal, so blocking
                // here only freezes the window behind the dialog itself.
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Select a parent folder containing SVN working copies")
                    .pick_folder()
                {
                    if self.config.add_parent_folder(&folder) {
                        self.persist();
                        self.rescan_projects();
                        self.add_log(&format!(
                            "Added parent folder: {} ({} working copies found)",
                            folder.display(),
                            self.projects.len()
                        ));
                        self.status_message = "Parent folder added.".to_string();
                    } else {
                        self.status_message = "That parent folder is already added.".to_string();
                    }
                }
                Task::none()
            }
            Message::RemoveParentFolder(parent) => {
                if self.is_running {
                    return Task::none();
                }
                self.config.parent_folders.retain(|p| p != &parent);
                self.persist();
                self.rescan_projects();
                self.add_log(&format!("Removed parent folder: {}", parent.display()));
                Task::none()
            }
            Message::AddStandaloneFolder => {
                if self.is_running {
                    return Task::none();
                }
                // Same modal native-folder dialog as Add Parent Folder.
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Select a single SVN working-copy folder")
                    .pick_folder()
                {
                    if self.projects.iter().any(|row| row.path == folder) {
                        self.status_message =
                            "That folder is already in the project list.".to_string();
                    } else if self.config.add_standalone_folder(&folder) {
                        self.persist();
                        self.rescan_projects();
                        if self.projects.iter().any(|row| row.path == folder) {
                            self.add_log(&format!("Added single folder: {}", folder.display()));
                            self.status_message = "Folder added.".to_string();
                        } else {
                            // Not a working copy: rescan produced a visible
                            // error row; the log line points at it.
                            self.add_log(&format!(
                                "Added single folder {} (no .svn inside; see the error above)",
                                folder.display()
                            ));
                            self.status_message =
                                "Folder added, but it is not an SVN working copy.".to_string();
                        }
                    } else {
                        self.status_message = "That folder is already added.".to_string();
                    }
                }
                Task::none()
            }
            Message::RemoveStandaloneFolder(folder) => {
                if self.is_running {
                    return Task::none();
                }
                self.config.standalone_folders.retain(|p| p != &folder);
                self.persist();
                self.rescan_projects();
                self.add_log(&format!("Removed single folder: {}", folder.display()));
                Task::none()
            }
            Message::Rescan => {
                if !self.is_running {
                    self.rescan_projects();
                    self.add_log(&format!(
                        "Rescan done: {} project(s), {} error(s)",
                        self.projects.len(),
                        self.scan_errors.len()
                    ));
                }
                Task::none()
            }
            Message::ToggleProjectEnabled(path, enabled) => {
                if self.is_running {
                    return Task::none();
                }
                if let Some(row) = self.row_mut(&path) {
                    row.enabled = enabled;
                }
                self.config.set_project_enabled(&path, enabled);
                self.persist();
                Task::none()
            }
            Message::UpdateAll => {
                let enabled: Vec<&ProjectRow> =
                    self.projects.iter().filter(|row| row.enabled).collect();
                let targets = Self::tasks_from(&enabled);
                self.start_run(targets, "toolbar")
            }
            Message::UpdateSelected => {
                let visible: Vec<&ProjectRow> = self
                    .visible_projects()
                    .into_iter()
                    .filter(|row| row.enabled)
                    .collect();
                let targets = Self::tasks_from(&visible);
                self.start_run(targets, "selected")
            }
            Message::UpdateSingle(path) => {
                let target = self
                    .projects
                    .iter()
                    .find(|row| row.path == path)
                    .map(|row| ProjectTask {
                        name: row.display_name(),
                        path: row.path.clone(),
                    });
                match target {
                    Some(task) => self.start_run(vec![task], "single project"),
                    None => Task::none(),
                }
            }
            Message::Stop => {
                if self.is_running {
                    self.cancel_flag.store(true, Ordering::SeqCst);
                    self.add_log("Stop requested; terminating the current update process...");
                    self.status_message = "Stopping...".to_string();
                }
                Task::none()
            }
            Message::PageSelected(page) => {
                // Field state (typed settings text, projects, log buffer)
                // lives on App, so switching pages loses nothing.
                self.page = page;
                Task::none()
            }
            Message::SearchChanged(value) => {
                self.search = value;
                Task::none()
            }
            Message::StatusFilterChanged(filter) => {
                self.status_filter = filter;
                Task::none()
            }
            Message::BrowseTortoisePath => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Select TortoiseProc.exe")
                    .add_filter("TortoiseProc.exe", &["exe"])
                    .set_file_name("TortoiseProc.exe")
                    .pick_file()
                {
                    self.config.tortoise_proc_path = path.clone();
                    self.tortoise_path_text = path.display().to_string();
                    self.persist();
                    self.add_log(&format!("TortoiseProc path set to: {}", path.display()));
                }
                Task::none()
            }
            Message::TortoisePathChanged(value) => {
                // Pending text only; applied (and persisted) on submit so
                // half-typed paths never reach the config file.
                self.tortoise_path_text = value;
                Task::none()
            }
            Message::TortoisePathSubmitted => {
                let path = PathBuf::from(self.tortoise_path_text.trim());
                self.config.tortoise_proc_path = path.clone();
                self.persist();
                if path.is_file() {
                    self.add_log(&format!("TortoiseProc.exe found at: {}", path.display()));
                } else {
                    self.add_log(&format!(
                        "TortoiseProc.exe not found at: {}",
                        path.display()
                    ));
                }
                Task::none()
            }
            Message::NotificationModeChanged(mode) => {
                self.config.notification_mode = mode;
                self.persist();
                self.add_log(&format!("Notification mode: {}", mode.label()));
                Task::none()
            }
            Message::WebhookEnabledToggled(enabled) => {
                self.config.webhook.enabled = enabled;
                self.persist();
                Task::none()
            }
            Message::WebhookPlatformChanged(platform) => {
                self.config.webhook.platform = platform;
                self.persist();
                self.add_log(&format!("Webhook platform: {}", platform.label()));
                Task::none()
            }
            Message::WebhookUrlChanged(value) => {
                self.webhook_url_text = value;
                Task::none()
            }
            Message::WebhookUrlSubmitted => {
                self.config.webhook.url = self.webhook_url_text.trim().to_string();
                self.persist();
                Task::none()
            }
            Message::WebhookProjectToggled(enabled) => {
                self.webhook_project_events = enabled;
                self.sync_webhook_events();
                self.persist();
                Task::none()
            }
            Message::WebhookRunToggled(enabled) => {
                self.webhook_run_events = enabled;
                self.sync_webhook_events();
                self.persist();
                Task::none()
            }
            Message::AutoStartToggled(enabled) => {
                // Update the registry first so a failure leaves the setting
                // and checkbox unchanged (visible revert).
                match (self.autostart_sync)(enabled) {
                    Ok(()) => {
                        self.config.auto_start = enabled;
                        self.persist();
                        self.add_log(&format!(
                            "Start with Windows {}.",
                            if enabled { "enabled" } else { "disabled" }
                        ));
                        self.status_message = if enabled {
                            "The app will start after you sign in to Windows.".to_string()
                        } else {
                            "The Windows startup entry was removed.".to_string()
                        };
                    }
                    Err(err) => {
                        self.add_log(&format!(
                            "Could not update the Windows startup entry: {err}"
                        ));
                        self.status_message =
                            "Start with Windows could not be changed.".to_string();
                    }
                }
                Task::none()
            }
            Message::StartMinimizedToggled(enabled) => {
                self.config.start_minimized = enabled;
                self.persist();
                self.add_log(&format!(
                    "Start minimized {} (applies on the next launch).",
                    if enabled { "enabled" } else { "disabled" }
                ));
                Task::none()
            }
            Message::MinimizeToTrayToggled(enabled) => {
                self.config.minimize_to_tray_on_close = enabled;
                self.persist();
                self.add_log(&format!(
                    "Minimize to tray on close {}.",
                    if enabled { "enabled" } else { "disabled" }
                ));
                if enabled && self.tray.is_none() {
                    self.add_log(
                        "Warning: the system tray is unavailable, so closing the window still exits.",
                    );
                }
                Task::none()
            }
            Message::AutoUpdateOnStartupToggled(enabled) => {
                self.config.auto_update_on_startup = enabled;
                self.persist();
                self.add_log(&format!(
                    "Auto-update on startup {}.",
                    if enabled { "enabled" } else { "disabled" }
                ));
                Task::none()
            }
            Message::RetentionChanged(value) => {
                self.retention_text = value;
                Task::none()
            }
            Message::RetentionSubmitted => {
                match self.retention_text.trim().parse::<u32>() {
                    Ok(days) => {
                        let days = days.min(3650);
                        self.config.log_retention_days = days;
                        self.retention_text = days.to_string();
                        self.log_store.set_retention_days(days);
                        self.persist();
                        self.add_log(&format!("Log retention set to {days} day(s)."));
                    }
                    Err(_) => {
                        self.add_log("Invalid retention value; keeping the previous setting.");
                        self.retention_text = self.config.log_retention_days.to_string();
                    }
                }
                Task::none()
            }
            Message::TestWebhook => {
                // The Test button sends even when the webhook is disabled,
                // by forcing a one-off copy of the settings.
                let mut settings = self.config.webhook.clone();
                settings.url = self.webhook_url_text.trim().to_string();
                if settings.url.is_empty() {
                    self.add_log("Test webhook aborted: the webhook URL is empty.");
                    return Task::none();
                }
                settings.enabled = true;
                if !settings
                    .events
                    .iter()
                    .any(|event| event == webhook::EVENT_RUN_FINISHED)
                {
                    settings
                        .events
                        .push(webhook::EVENT_RUN_FINISHED.to_string());
                }
                // A Discord webhook URL contains a secret token; keep it
                // out of the log panel and daily log files.
                let destination = if settings.platform == WebhookPlatform::Discord {
                    "Discord webhook URL (hidden)".to_string()
                } else {
                    settings.url.clone()
                };
                self.add_log(&format!("Sending test webhook to {destination} ..."));
                let trigger = self.run_trigger.clone();
                Task::perform(
                    async move {
                        let payload = webhook::WebhookPayload::test("settings-test");
                        let _ = trigger;
                        webhook::send(&settings, &payload)
                            .await
                            .map(|()| "Test webhook delivered".to_string())
                    },
                    Message::SideEffectDone,
                )
            }
            Message::CopyLog => iced::clipboard::write(self.log_store.text()),
            Message::ExportLog => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Export log")
                    .add_filter("Log files", &["log", "txt"])
                    .set_file_name("svn-update-assistant.log")
                    .save_file()
                {
                    match std::fs::write(&path, self.log_store.text()) {
                        Ok(()) => {
                            self.add_log(&format!("Log exported to {}", path.display()));
                        }
                        Err(err) => {
                            self.add_log(&format!("Log export failed ({}): {err}", path.display()));
                        }
                    }
                }
                Task::none()
            }
            Message::ClearLog => {
                self.log_store.clear_panel();
                self.add_log("Log panel cleared (daily log files are kept on disk).");
                Task::none()
            }
            Message::StickToBottomToggled(value) => {
                self.stick_to_bottom = value;
                Task::none()
            }
            Message::WindowIdDiscovered(id) => {
                if let Some(id) = id {
                    self.window_id = Some(id);
                    // A hidden start without a tray would leave no reachable
                    // UI, so fall back to showing the window.
                    if self.tray.is_none() && self.launch.start_hidden {
                        self.launch.start_hidden = false;
                        self.add_log("System tray is unavailable; showing the window instead.");
                        return Task::batch([
                            window::set_mode(id, window::Mode::Windowed),
                            window::gain_focus(id),
                        ]);
                    }
                }
                Task::none()
            }
            Message::WindowCloseRequested(id) => {
                self.window_id = Some(id);
                if self.pending_quit {
                    return window::close(id);
                }
                match close_behavior(self.tray.is_some(), self.config.minimize_to_tray_on_close) {
                    CloseBehavior::HideToTray => self.hide_window(id),
                    CloseBehavior::Exit => self.request_quit(),
                }
            }
            Message::TrayAction(action) => match action {
                tray::TrayAction::Show => self.show_window(),
                tray::TrayAction::Quit => self.request_quit(),
            },
            Message::AutoUpdateDue => {
                // One-shot: never schedule or evaluate it twice.
                if self.auto_update_handled {
                    return Task::none();
                }
                self.auto_update_handled = true;
                if !self.launch.autostart_launch || !self.config.auto_update_on_startup {
                    return Task::none();
                }
                if self.is_running {
                    self.add_log(
                        "Startup auto-update skipped because an update is already running.",
                    );
                    return Task::none();
                }
                if self.pending_quit {
                    return Task::none();
                }
                self.add_log("Startup auto-update is due; starting enabled projects.");
                let enabled: Vec<&ProjectRow> =
                    self.projects.iter().filter(|row| row.enabled).collect();
                let targets = Self::tasks_from(&enabled);
                self.start_run(targets, "startup")
            }
            Message::AppUpdateCheckDue => {
                // The scheduled check only runs when the option stayed on.
                if self.config.auto_check_updates {
                    self.start_app_update_check()
                } else {
                    Task::none()
                }
            }
            Message::CheckUpdatesNow => self.start_app_update_check(),
            Message::AppUpdateChecked(result) => {
                self.app_update_busy = false;
                match result {
                    Ok(Some(info)) => {
                        self.available_app_update = Some(info.clone());
                        self.app_update_status = format!("Version {} is available.", info.version);
                        self.add_log(&format!(
                            "App update available: version {} (current {}).",
                            info.version,
                            env!("CARGO_PKG_VERSION")
                        ));
                        // Toast so the user notices even from the tray/other
                        // page; installing still requires the Settings click.
                        let version = info.version.to_string();
                        Task::perform(
                            async move {
                                notify::send_toast(
                                    "SVN Update Assistant",
                                    &format!(
                                        "Version {version} is available. Open Settings to install."
                                    ),
                                )
                                .map(|_| "App update toast sent".to_string())
                            },
                            Message::SideEffectDone,
                        )
                    }
                    Ok(None) => {
                        self.available_app_update = None;
                        self.app_update_status =
                            format!("You are up to date (v{}).", env!("CARGO_PKG_VERSION"));
                        self.add_log("App update check: no newer version available.");
                        Task::none()
                    }
                    Err(err) => {
                        // Check failures are log-only: never disturb the user
                        // beyond the Updates status line.
                        self.app_update_status = "Update check failed (see log).".to_string();
                        self.add_log(&format!("App update check failed: {err}"));
                        Task::none()
                    }
                }
            }
            Message::InstallAppUpdate => {
                if self.is_running {
                    // Installing mid-run would replace the exe under the
                    // active SVN run; refuse until the run finishes.
                    self.add_log(
                        "App update install blocked: an SVN update is running. Stop it first.",
                    );
                    self.app_update_status =
                        "Cannot install while an SVN update is running.".to_string();
                    return Task::none();
                }
                if app_update_install_blocked(
                    self.is_running,
                    self.pending_quit,
                    self.app_update_busy,
                    self.available_app_update.is_some(),
                ) {
                    return Task::none();
                }
                let info = self.available_app_update.clone().expect("checked above");
                self.app_update_busy = true;
                self.app_update_status = format!("Downloading version {}...", info.version);
                self.add_log(&format!(
                    "Downloading app update version {} (SHA-256 verification included).",
                    info.version
                ));
                Task::perform(
                    async move { updater::download_verified(&info).await },
                    Message::AppUpdateDownloaded,
                )
            }
            Message::AppUpdateDownloaded(result) => {
                self.app_update_busy = false;
                match result {
                    Ok(downloaded) => {
                        // Installer-managed copies run the verified Setup
                        // silently, which refreshes the uninstaller and the
                        // Windows install version; portable copies replace
                        // the exe. Either way this process exits next and
                        // the new version relaunches.
                        if downloaded.via_installer {
                            self.add_log(
                                "App update downloaded and verified; launching the installer.",
                            );
                        } else {
                            self.add_log("App update downloaded and verified; installing.");
                        }
                        self.app_update_status = "Installing update...".to_string();
                        // Relaunch passes --minimized only for a real
                        // autostart launch, so the SVN startup auto-update
                        // is not falsely triggered by this relaunch.
                        match updater::apply_update(&downloaded, self.launch.autostart_launch) {
                            Ok(()) => iced::exit(),
                            Err(err) => {
                                self.app_update_status =
                                    "Update install failed (see log).".to_string();
                                self.add_log(&format!("App update install failed: {err}"));
                                Task::none()
                            }
                        }
                    }
                    Err(err) => {
                        self.app_update_status = "Update download failed (see log).".to_string();
                        self.add_log(&format!("App update download failed: {err}"));
                        Task::none()
                    }
                }
            }
            Message::AutoCheckUpdatesToggled(enabled) => {
                self.config.auto_check_updates = enabled;
                self.persist();
                self.add_log(&format!(
                    "Automatically check for app updates {}.",
                    if enabled { "enabled" } else { "disabled" }
                ));
                Task::none()
            }
            Message::WorkerProgress(event) => match &event {
                WorkerEvent::ProjectStarted { name, path } => {
                    if self.row_mut(path).is_none() {
                        // Fall back to the name in case paths differ in
                        // normalization between scan and runner.
                        if let Some(row) = self.projects.iter_mut().find(|row| row.name == *name) {
                            row.status = RowStatus::Running;
                        }
                    } else if let Some(row) = self.row_mut(path) {
                        row.status = RowStatus::Running;
                    }
                    Task::none()
                }
                WorkerEvent::LogLine(line) => {
                    self.add_log(line);
                    Task::none()
                }
                WorkerEvent::ProjectFinished {
                    name,
                    path,
                    status,
                    finished_at,
                    duration_ms,
                    message,
                    ..
                } => {
                    self.add_log(&format!(
                        "{name}: {} - {message} ({:.1}s)",
                        status.label(),
                        *duration_ms as f64 / 1000.0
                    ));
                    if let Some(row) = self.row_mut(path) {
                        row.status = RowStatus::from_project_status(*status);
                        row.last_run = Some(shorten_timestamp(finished_at));
                        row.duration_ms = Some(*duration_ms);
                    }
                    self.project_side_effects(&event)
                }
                WorkerEvent::RunFinished {
                    summary, cancelled, ..
                } => {
                    self.is_running = false;
                    let prefix = if *cancelled {
                        "Run stopped"
                    } else {
                        "Run finished"
                    };
                    self.status_message = format!("{prefix}: {}", summary.describe());
                    let side_effects = self.run_side_effects(&event);
                    if self.pending_quit {
                        self.pending_quit = false;
                        return Task::batch([side_effects, self.close_window()]);
                    }
                    side_effects
                }
            },
            Message::WorkerFinished(result) => {
                if let Err(err) = result {
                    self.is_running = false;
                    self.add_log(&format!("Update runner error: {err}"));
                    self.status_message = "Update runner error; see log.".to_string();
                }
                if self.pending_quit {
                    self.pending_quit = false;
                    return self.close_window();
                }
                Task::none()
            }
            Message::SideEffectDone(result) => {
                if let Err(err) = result {
                    self.add_log(&format!("Notification/webhook problem: {err}"));
                }
                Task::none()
            }
        }
    }

    /// Rebuilds the webhook event list from the two settings checkboxes.
    fn sync_webhook_events(&mut self) {
        let mut events = Vec::new();
        if self.webhook_project_events {
            events.push(webhook::EVENT_PROJECT_FINISHED.to_string());
        }
        if self.webhook_run_events {
            events.push(webhook::EVENT_RUN_FINISHED.to_string());
        }
        self.config.webhook.events = events;
    }

    fn view(&self) -> Element<'_, Message> {
        // The header stays visible on both pages so the run status (and
        // Stop, while running) is reachable from Settings too.
        let mut header = row![
            text("SVN Update Assistant").size(22),
            text(self.status_message.clone())
                .width(Length::Fill)
                .align_x(Right),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if self.is_running {
            header = header.push(button(text("Stop")).on_press(Message::Stop).padding(8));
        }

        let mut content = column![header, self.nav_view()].spacing(12).padding(16);

        content = match self.page {
            Page::Projects => {
                // Toolbar actions are replaced by the header Stop while a
                // run is active. The log panel lives only on this page,
                // below the project table.
                let mut page = content;
                if !self.is_running {
                    page = page.push(self.toolbar_view());
                }
                page.push(self.parents_view())
                    .push(self.projects_view())
                    .push(self.log_view())
            }
            // Settings owns the full page height and scrolls internally;
            // no log panel competes for space here.
            Page::Settings => content.push(self.settings_view()),
        };

        // Credit and license footer: who built this, its license, and
        // where the project lives. Shown on both pages.
        content
            .push(
                column![
                    text("Developed by Ardi Putra · Code generated by AI")
                        .size(12)
                        .style(|_theme| muted_text_style()),
                    text("Licensed under GNU GPL v3.0")
                        .size(12)
                        .style(|_theme| muted_text_style()),
                    text("github.com/ardiputracode/svn-update-assistant")
                        .size(12)
                        .style(|_theme| muted_text_style()),
                ]
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .spacing(2),
            )
            .into()
    }

    /// Projects/Settings tab row below the header.
    fn nav_view(&self) -> Element<'_, Message> {
        row![
            self.page_tab("Projects", Page::Projects),
            self.page_tab("Settings", Page::Settings),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    /// One navigation tab. The active page uses the primary button style
    /// so the current page is recognizable from either page.
    fn page_tab(&self, label: &'static str, page: Page) -> Element<'_, Message> {
        let mut tab = button(text(label))
            .on_press(Message::PageSelected(page))
            .padding([8, 16]);
        if self.page == page {
            tab = tab.style(button::primary);
        }
        tab.into()
    }

    /// Toolbar row: folder/rescan/update actions. Shown only while idle;
    /// while running, the header Stop button replaces these actions and
    /// page navigation is handled by the tabs above.
    fn toolbar_view(&self) -> Element<'_, Message> {
        row![
            button(text("Add Parent Folder"))
                .on_press(Message::AddParentFolder)
                .padding(8),
            button(text("Add Folder"))
                .on_press(Message::AddStandaloneFolder)
                .padding(8),
            button(text("Rescan")).on_press(Message::Rescan).padding(8),
            button(text("Update All"))
                .on_press(Message::UpdateAll)
                .padding(8),
            button(text("Update Selected"))
                .on_press(Message::UpdateSelected)
                .padding(8),
        ]
        .spacing(8)
        .into()
    }

    /// Configured parent folders and individually added folders, each with
    /// a Remove button, plus scan errors.
    fn parents_view(&self) -> Element<'_, Message> {
        let mut col: Column<'_, Message> = column![].spacing(4);
        if self.config.parent_folders.is_empty() && self.config.standalone_folders.is_empty() {
            col = col.push(text(
                "No folders yet. Use \"Add Parent Folder\" for a folder containing working copies, or \"Add Folder\" for a single working copy.",
            ));
        } else {
            for parent in &self.config.parent_folders {
                let remove_button: Element<'_, Message> = if self.is_running {
                    button(text("Remove")).padding(4).into()
                } else {
                    button(text("Remove"))
                        .on_press(Message::RemoveParentFolder(parent.clone()))
                        .padding(4)
                        .into()
                };
                col = col.push(
                    row![
                        text(parent.display().to_string())
                            .width(Length::Fill)
                            .size(14),
                        remove_button,
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }
        for folder in &self.config.standalone_folders {
            let remove_button: Element<'_, Message> = if self.is_running {
                button(text("Remove")).padding(4).into()
            } else {
                button(text("Remove"))
                    .on_press(Message::RemoveStandaloneFolder(folder.clone()))
                    .padding(4)
                    .into()
            };
            col = col.push(
                row![
                    text(format!("{} (single folder)", folder.display()))
                        .width(Length::Fill)
                        .size(14),
                    remove_button,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        for error in &self.scan_errors {
            col = col.push(text(format!("⚠ {error}")).style(|_theme| error_text_style()));
        }
        col.into()
    }

    /// Search row, status filter, and the scrolling project list.
    fn projects_view(&self) -> Element<'_, Message> {
        let visible = self.visible_projects();
        let search_input: TextInput<'_, Message> =
            text_input("Search projects by name or path...", &self.search)
                .on_input(Message::SearchChanged)
                .padding(8);
        let filter_picker = pick_list(
            StatusFilter::all(),
            Some(self.status_filter),
            Message::StatusFilterChanged,
        )
        .placeholder("Filter")
        .width(190);
        let count_text = text(format!(
            "{} of {} project(s) shown",
            visible.len(),
            self.projects.len()
        ))
        .size(13);

        let mut list: Column<'_, Message> = column![].spacing(6);
        if self.projects.is_empty()
            && self.config.parent_folders.is_empty()
            && self.config.standalone_folders.is_empty()
        {
            list = list.push(
                text("No folders yet. Add a parent folder or a single folder to see working copies here.")
                    .size(15),
            );
        } else if self.projects.is_empty() && self.scan_errors.is_empty() {
            list =
                list.push(text("No SVN working copies found in the configured folders.").size(15));
        } else if visible.is_empty() {
            list = list.push(text("No projects match the current search/filter.").size(15));
        } else {
            for project in &visible {
                list = list.push(self.project_row_view(project));
            }
        }

        column![
            row![search_input, filter_picker, count_text]
                .spacing(8)
                .align_y(Alignment::Center),
            scrollable(list).height(Length::Fill),
        ]
        .spacing(8)
        .height(Length::Fill)
        .into()
    }

    /// One project row: enable checkbox, paths, status, and Update button.
    fn project_row_view<'a>(&self, project: &ProjectRow) -> Element<'a, Message> {
        let path = project.path.clone();
        let toggle_path = project.path.clone();
        let update_button: Element<'a, Message> = if self.is_running {
            button(text("Update")).padding(6).into()
        } else {
            button(text("Update"))
                .on_press(Message::UpdateSingle(path))
                .padding(6)
                .into()
        };
        row![
            checkbox(project.enabled)
                .on_toggle(move |enabled| Message::ToggleProjectEnabled(
                    toggle_path.clone(),
                    enabled
                ))
                .size(18),
            text(project.display_name()).width(190),
            text(project.path.display().to_string())
                .width(Length::Fill)
                .size(13),
            text(project.status.display()).width(140),
            text(project.last_run.clone().unwrap_or_else(|| "-".to_string()))
                .width(130)
                .size(13),
            text(format_duration(project.duration_ms))
                .width(75)
                .size(13),
            update_button,
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    /// "Install update" row of the Updates section: shown only when a newer
    /// version was found, and inert while an SVN run is active, while
    /// quitting, or while a check/download is busy.
    fn app_update_install_row(&self) -> Element<'_, Message> {
        let Some(info) = &self.available_app_update else {
            return text("No update available.").size(13).into();
        };
        let blocked = app_update_install_blocked(
            self.is_running,
            self.pending_quit,
            self.app_update_busy,
            true,
        );
        let button: Element<'_, Message> = if blocked {
            button(text("Install update")).padding(6).into()
        } else {
            button(text("Install update"))
                .on_press(Message::InstallAppUpdate)
                .padding(6)
                .into()
        };
        let hint = if self.is_running {
            "Stop the current update run first."
        } else {
            "Downloads, verifies SHA-256, replaces the app, and relaunches."
        };
        row![
            text(format!("Version {} is available.", info.version)).width(280),
            button,
            text(hint).size(13).style(|_theme| muted_text_style()),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    }

    /// Settings page: TortoiseProc path, notifications, webhook, log
    /// retention, startup/tray options, and app updates. Owns the full page.
    fn settings_view(&self) -> Element<'_, Message> {
        let tortoise_found = self.config.tortoise_proc_path.is_file();
        let found_text: Element<'_, Message> = if tortoise_found {
            text("✓ Found")
                .style(|_theme| text::Style {
                    color: Some(Color::from_rgb8(80, 200, 120)),
                })
                .into()
        } else {
            text("✗ Not found")
                .style(|_theme| error_text_style())
                .into()
        };

        let mode_picker = pick_list(
            NotificationMode::all(),
            Some(self.config.notification_mode),
            Message::NotificationModeChanged,
        )
        .placeholder("Notification mode")
        .width(220);

        let webhook_platform_picker = pick_list(
            WebhookPlatform::all(),
            Some(self.config.webhook.platform),
            Message::WebhookPlatformChanged,
        )
        .placeholder("Webhook platform")
        .width(220);

        let webhook_hint = match self.config.webhook.platform {
            WebhookPlatform::Generic => "Posts the JSON payload to any HTTP endpoint.",
            WebhookPlatform::Discord => {
                "Sends one formatted embed per event to a Discord webhook URL."
            }
        };

        let settings = column![
            section_heading("Settings"),
            row![
                text("TortoiseProc.exe path:").width(190),
                text_input(
                    "C:\\Program Files\\TortoiseSVN\\bin\\TortoiseProc.exe",
                    &self.tortoise_path_text
                )
                .on_input(Message::TortoisePathChanged)
                .on_submit(Message::TortoisePathSubmitted)
                .width(Length::Fill)
                .padding(6),
                button(text("Browse"))
                    .on_press(Message::BrowseTortoisePath)
                    .padding(6),
                found_text,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text("Notifications:").width(190),
                mode_picker,
                text("Controls the toast for finished projects and runs.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                text("Webhook platform:").width(190),
                webhook_platform_picker,
                text(webhook_hint)
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                checkbox(self.config.webhook.enabled)
                    .label("Webhook enabled")
                    .on_toggle(Message::WebhookEnabledToggled)
                    .size(17),
                text("URL:").width(40),
                text_input(
                    self.config.webhook.platform.url_placeholder(),
                    &self.webhook_url_text,
                )
                    .on_input(Message::WebhookUrlChanged)
                    .on_submit(Message::WebhookUrlSubmitted)
                    .width(Length::Fill)
                    .padding(6),
                button(text("Test"))
                    .on_press(Message::TestWebhook)
                    .padding(6),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                checkbox(self.webhook_project_events)
                    .label("Send on project finished")
                    .on_toggle(Message::WebhookProjectToggled)
                    .size(17),
                checkbox(self.webhook_run_events)
                    .label("Send on run finished")
                    .on_toggle(Message::WebhookRunToggled)
                    .size(17),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            row![
                text("Log retention (days):").width(190),
                text_input("30", &self.retention_text)
                    .on_input(Message::RetentionChanged)
                    .on_submit(Message::RetentionSubmitted)
                    .width(90)
                    .padding(6),
                text("Older daily log files are deleted automatically.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            section_heading("Startup and tray"),
            row![
                checkbox(self.config.auto_start)
                    .label("Start with Windows")
                    .on_toggle(Message::AutoStartToggled)
                    .size(17),
                text("Adds the app to Task Manager > Startup apps.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                checkbox(self.config.start_minimized)
                    .label("Start minimized")
                    .on_toggle(Message::StartMinimizedToggled)
                    .size(17),
                text("Opens hidden in the system tray.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                checkbox(self.config.minimize_to_tray_on_close)
                    .label("Minimize to tray on close")
                    .on_toggle(Message::MinimizeToTrayToggled)
                    .size(17),
                text("Closing the window keeps the app available in the tray.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                checkbox(self.config.auto_update_on_startup)
                    .label("Auto-update on startup")
                    .on_toggle(Message::AutoUpdateOnStartupToggled)
                    .size(17),
                text("Runs enabled projects 60 seconds after a Windows startup launch.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                text("System tray:").width(190),
                if self.tray.is_some() {
                    text("Active")
                } else {
                    text("Unavailable; closing the window exits the app.")
                        .style(|_theme| error_text_style())
                },
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            section_heading("Updates"),
            row![
                text(format!("Current version: v{}", env!("CARGO_PKG_VERSION"))).width(190),
                text("Checks GitHub Releases for a newer app version.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                checkbox(self.config.auto_check_updates)
                    .label("Automatically check for app updates")
                    .on_toggle(Message::AutoCheckUpdatesToggled)
                    .size(17),
                text("10 seconds after start; installing always needs your click.")
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                button(text("Check now"))
                    .on_press(Message::CheckUpdatesNow)
                    .padding(6),
                text(self.app_update_status.clone())
                    .size(13)
                    .style(|_theme| muted_text_style()),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            self.app_update_install_row(),
        ]
        .spacing(10);
        // The Settings page owns the full window height (no log panel
        // competes for space here), so it simply fills and scrolls.
        scrollable(settings).height(Length::Fill).into()
    }

    /// Bottom log panel with Copy/Export/Clear and stick-to-bottom scroll.
    fn log_view(&self) -> Element<'_, Message> {
        let mut lines: Column<'_, Message> = column![].spacing(2);
        if self.log_store.is_empty() {
            lines = lines.push(text("(no log lines yet)").size(13));
        } else {
            for line in self.log_store.lines() {
                lines = lines.push(text(line.to_string()).size(13));
            }
        }
        let mut scroller = scrollable(lines).height(190.0);
        if self.stick_to_bottom {
            scroller = scroller.anchor_bottom();
        }

        column![
            row![
                text("Log").size(15),
                checkbox(self.stick_to_bottom)
                    .label("Stick to bottom")
                    .on_toggle(Message::StickToBottomToggled)
                    .size(16),
                button(text("Copy")).on_press(Message::CopyLog).padding(6),
                button(text("Export"))
                    .on_press(Message::ExportLog)
                    .padding(6),
                button(text("Clear")).on_press(Message::ClearLog).padding(6),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            container(scroller).padding(8),
        ]
        .spacing(6)
        .into()
    }
}

/// Bridges the tray action receiver into the Iced subscription runtime.
///
/// The returned stream stays alive for the app lifetime; tray-icon's blocking
/// global receivers are drained by `tray::spawn_event_forwarder`.
fn tray_action_stream() -> impl iced::futures::Stream<Item = tray::TrayAction> + Send + 'static {
    iced::stream::channel(
        16,
        |mut output: iced::futures::channel::mpsc::Sender<tray::TrayAction>| async move {
            let mut receiver = tray::spawn_event_forwarder();
            while let Some(action) = receiver.recv().await {
                if output.send(action).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// Consistent heading text for a Settings page section.
fn section_heading(label: &str) -> Element<'_, Message> {
    text(label.to_string()).size(16).into()
}

/// Muted gray text style used for secondary information (credit footer).
fn muted_text_style() -> text::Style {
    text::Style {
        color: Some(Color::from_rgb8(150, 150, 160)),
    }
}

/// Red text style used for error lines and the "not found" indicator.
fn error_text_style() -> text::Style {
    text::Style {
        color: Some(Color::from_rgb8(230, 90, 90)),
    }
}

/// Formats a millisecond duration for the project list (`-` when absent).
fn format_duration(duration_ms: Option<u64>) -> String {
    match duration_ms {
        Some(ms) => format!("{:.1}s", ms as f64 / 1000.0),
        None => "-".to_string(),
    }
}

/// `2026-12-11T10:00:00+07:00` -> `2026-12-11 10:00` for the list column.
fn shorten_timestamp(rfc3339: &str) -> String {
    let compact = rfc3339.replace('T', " ");
    compact.chars().take(16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Builds an app backed by temp folders:
    /// `<root>/projects/Alpha` (svn), `Beta` (svn), `Plain` (no svn).
    fn test_app(root: &Path) -> App {
        let projects_dir = root.join("projects");
        fs::create_dir_all(projects_dir.join("Alpha").join(".svn")).unwrap();
        fs::create_dir_all(projects_dir.join("Beta").join(".svn")).unwrap();
        fs::create_dir_all(projects_dir.join("Plain")).unwrap();

        let mut config = AppConfig::default();
        config.parent_folders.push(projects_dir.clone());
        // Point at a guaranteed-missing exe unless a test overrides it.
        config.tortoise_proc_path = root.join("missing-TortoiseProc.exe");
        config.notification_mode = NotificationMode::Off;
        config.webhook.enabled = false;

        App::new_with(config, root.join("config.json"), root.join("data"))
    }

    fn row_named<'a>(app: &'a App, name: &str) -> &'a ProjectRow {
        app.projects
            .iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("row {name} not found"))
    }

    #[test]
    fn boot_state_scans_only_svn_projects() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        assert_eq!(app.projects.len(), 2, "Plain must be ignored");
        assert!(row_named(&app, "Alpha").enabled);
        assert!(app.scan_errors.is_empty());
        assert!(!app.is_running);
    }

    #[test]
    fn missing_parent_folder_becomes_visible_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config.parent_folders.push(dir.path().join("gone"));
        let app = App::new_with(
            config,
            dir.path().join("config.json"),
            dir.path().join("data"),
        );
        assert_eq!(app.scan_errors.len(), 1);
        assert!(app.scan_errors[0].contains("does not exist"));
        // The error state must render without panicking.
        let _element = app.view();
    }

    #[test]
    fn toggling_enabled_updates_row_config_and_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        let alpha_path = row_named(&app, "Alpha").path.clone();

        let _ = app.update(Message::ToggleProjectEnabled(alpha_path.clone(), false));

        assert!(!row_named(&app, "Alpha").enabled);
        assert!(!app.config.project_enabled(&alpha_path));
        let reloaded = AppConfig::load_from(&app.config_path).unwrap();
        assert!(!reloaded.project_enabled(&alpha_path));
    }

    #[test]
    fn update_all_with_missing_executable_stays_idle_and_logs_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        let _ = app.update(Message::UpdateAll);

        assert!(!app.is_running, "run must not start without the exe");
        assert!(app.status_message.contains("not found"));
        assert!(app.log_store.text().contains("not found"));
    }

    #[test]
    fn update_all_with_valid_executable_starts_run_and_stop_sets_flag() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        // Any existing file works as a stand-in for validation purposes;
        // worker events are then fed manually (no real process runs here).
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        app.tortoise_path_text = app.config.tortoise_proc_path.display().to_string();

        let _task = app.update(Message::UpdateAll);
        assert!(app.is_running);
        assert!(app.log_store.text().contains("Update started"));

        let _ = app.update(Message::Stop);
        assert!(
            app.cancel_flag.load(Ordering::SeqCst),
            "Stop must set the cancel flag"
        );
        assert!(app.is_running, "run ends via RunFinished, not Stop alone");
    }

    #[test]
    fn worker_events_drive_row_status_log_and_summary() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        let alpha_path = row_named(&app, "Alpha").path.clone();
        let beta_path = row_named(&app, "Beta").path.clone();

        let _ = app.update(Message::UpdateAll);
        assert!(app.is_running);

        let _ = app.update(Message::WorkerProgress(WorkerEvent::ProjectStarted {
            name: "Alpha".to_string(),
            path: alpha_path.clone(),
        }));
        assert_eq!(row_named(&app, "Alpha").status, RowStatus::Running);

        let _ = app.update(Message::WorkerProgress(WorkerEvent::LogLine(
            "hello from runner".to_string(),
        )));
        assert!(app.log_store.text().contains("hello from runner"));

        let _ = app.update(Message::WorkerProgress(WorkerEvent::ProjectFinished {
            name: "Alpha".to_string(),
            path: alpha_path.clone(),
            status: ProjectStatus::Succeeded,
            started_at: "2026-12-11T10:00:00+07:00".to_string(),
            finished_at: "2026-12-11T10:00:03+07:00".to_string(),
            duration_ms: 3000,
            message: "completed (inferred from clean exit)".to_string(),
        }));
        let alpha = row_named(&app, "Alpha");
        assert_eq!(alpha.status, RowStatus::Succeeded);
        assert_eq!(alpha.duration_ms, Some(3000));
        assert_eq!(alpha.last_run.as_deref(), Some("2026-12-11 10:00"));

        let _ = app.update(Message::WorkerProgress(WorkerEvent::ProjectFinished {
            name: "Beta".to_string(),
            path: beta_path,
            status: ProjectStatus::Failed,
            started_at: "2026-12-11T10:00:03+07:00".to_string(),
            finished_at: "2026-12-11T10:00:04+07:00".to_string(),
            duration_ms: 1000,
            message: "update failed (exit code 1)".to_string(),
        }));

        let summary = runner::RunSummary {
            total: 2,
            succeeded: 1,
            failed: 1,
            ..Default::default()
        };
        let _ = app.update(Message::WorkerProgress(WorkerEvent::RunFinished {
            summary,
            cancelled: false,
            started_at: "2026-12-11T10:00:00+07:00".to_string(),
            finished_at: "2026-12-11T10:00:04+07:00".to_string(),
            duration_ms: 4000,
        }));

        assert!(!app.is_running);
        assert!(
            app.status_message.contains("1 succeeded"),
            "{}",
            app.status_message
        );
        assert!(
            app.status_message.contains("1 failed"),
            "{}",
            app.status_message
        );

        // The daily log file must contain everything the panel shows.
        let today = chrono::Local::now().date_naive();
        let file_text = fs::read_to_string(app.log_store.daily_file_path(today)).unwrap();
        for line in app.log_store.text().lines() {
            assert!(file_text.contains(line), "daily log missing: {line}");
        }
    }

    #[test]
    fn search_and_status_filter_limit_visible_projects() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        let _ = app.update(Message::SearchChanged("alp".to_string()));
        let visible = app.visible_projects();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].name, "Alpha");

        let _ = app.update(Message::SearchChanged(String::new()));
        let beta_path = row_named(&app, "Beta").path.clone();
        let _ = app.update(Message::ToggleProjectEnabled(beta_path, false));
        let _ = app.update(Message::StatusFilterChanged(StatusFilter::Disabled));
        let visible = app.visible_projects();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].name, "Beta");
    }

    #[test]
    fn settings_toggles_update_config() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        let _ = app.update(Message::NotificationModeChanged(NotificationMode::Every));
        assert_eq!(app.config.notification_mode, NotificationMode::Every);

        let _ = app.update(Message::WebhookEnabledToggled(true));
        assert!(app.config.webhook.enabled);

        let _ = app.update(Message::WebhookPlatformChanged(WebhookPlatform::Discord));
        assert_eq!(app.config.webhook.platform, WebhookPlatform::Discord);

        let _ = app.update(Message::WebhookPlatformChanged(WebhookPlatform::Generic));
        assert_eq!(app.config.webhook.platform, WebhookPlatform::Generic);

        let _ = app.update(Message::WebhookProjectToggled(true));
        assert!(app
            .config
            .webhook
            .events
            .iter()
            .any(|e| e == webhook::EVENT_PROJECT_FINISHED));

        let _ = app.update(Message::WebhookProjectToggled(false));
        assert!(!app
            .config
            .webhook
            .events
            .iter()
            .any(|e| e == webhook::EVENT_PROJECT_FINISHED));

        let _ = app.update(Message::RetentionSubmitted);
        assert_eq!(app.config.log_retention_days, 30);
    }

    #[test]
    fn startup_settings_persist_and_registry_failure_reverts() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.autostart_sync = |_| Ok(());

        let _ = app.update(Message::AutoStartToggled(true));
        let _ = app.update(Message::StartMinimizedToggled(true));
        let _ = app.update(Message::MinimizeToTrayToggled(true));
        let _ = app.update(Message::AutoUpdateOnStartupToggled(true));
        assert!(app.config.auto_start);
        assert!(app.config.start_minimized);
        assert!(app.config.minimize_to_tray_on_close);
        assert!(app.config.auto_update_on_startup);
        let reloaded = AppConfig::load_from(&app.config_path).unwrap();
        assert!(reloaded.auto_start);
        assert!(reloaded.start_minimized);
        assert!(reloaded.minimize_to_tray_on_close);
        assert!(reloaded.auto_update_on_startup);

        // A failed registry write must keep the previous setting and disk
        // state, so the checkbox visibly reverts instead of lying.
        app.autostart_sync = |_| Err("access denied".to_string());
        let _ = app.update(Message::AutoStartToggled(false));
        assert!(app.config.auto_start);
        assert!(AppConfig::load_from(&app.config_path).unwrap().auto_start);
        assert!(app.log_store.text().contains("access denied"));
        let _ = app.view();
    }

    #[test]
    fn close_behavior_requires_both_tray_and_setting() {
        assert_eq!(close_behavior(true, true), CloseBehavior::HideToTray);
        assert_eq!(close_behavior(false, true), CloseBehavior::Exit);
        assert_eq!(close_behavior(true, false), CloseBehavior::Exit);
        assert_eq!(close_behavior(false, false), CloseBehavior::Exit);
    }

    #[cfg(windows)]
    #[test]
    fn close_to_tray_hides_and_logs_the_hint_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.tray = Some(tray::Tray::test_stub());
        app.config.minimize_to_tray_on_close = true;

        let _ = app.update(Message::WindowCloseRequested(window::Id::unique()));
        assert!(app.tray_hint_shown);
        assert!(!app.pending_quit);
        assert!(app
            .log_store
            .text()
            .contains("Minimized to the system tray"));

        // The hint is session-only: a second hide must not duplicate it.
        let _ = app.update(Message::WindowCloseRequested(window::Id::unique()));
        assert_eq!(
            app.log_store
                .text()
                .matches("Minimized to the system tray")
                .count(),
            1
        );
    }

    #[test]
    fn close_while_running_cancels_then_quits_after_run_finished() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        app.config.minimize_to_tray_on_close = true;

        let _ = app.update(Message::UpdateAll);
        assert!(app.is_running);
        let _ = app.update(Message::WindowCloseRequested(window::Id::unique()));
        assert!(app.pending_quit);
        assert!(app.cancel_flag.load(Ordering::SeqCst));

        let _ = app.update(Message::WorkerProgress(WorkerEvent::RunFinished {
            summary: runner::RunSummary::default(),
            cancelled: true,
            started_at: "2026-12-14T09:00:00+07:00".to_string(),
            finished_at: "2026-12-14T09:00:01+07:00".to_string(),
            duration_ms: 1000,
        }));
        assert!(!app.pending_quit);
        assert!(!app.is_running);
    }

    #[test]
    fn hidden_start_without_tray_reopens_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.launch.start_hidden = true;

        let _ = app.update(Message::WindowIdDiscovered(Some(window::Id::unique())));
        assert!(!app.launch.start_hidden);
        assert!(app.log_store.text().contains("showing the window instead"));
    }

    /// Builds an app that looks like a Windows autostart launch with a valid
    /// executable and the auto-update option enabled.
    fn startup_app(root: &Path) -> App {
        let mut app = test_app(root);
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        app.tortoise_path_text = app.config.tortoise_proc_path.display().to_string();
        app.launch = LaunchOptions {
            autostart_launch: true,
            start_hidden: true,
        };
        app.config.auto_update_on_startup = true;
        app
    }

    #[test]
    fn auto_update_runs_enabled_projects_after_an_autostart_launch() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = startup_app(dir.path());
        let beta_path = row_named(&app, "Beta").path.clone();
        let _ = app.update(Message::ToggleProjectEnabled(beta_path, false));

        let _ = app.update(Message::AutoUpdateDue);
        assert!(app.auto_update_handled);
        assert!(app.is_running);
        assert_eq!(app.run_trigger, "startup");
        assert!(app
            .log_store
            .text()
            .contains("Update started for 1 project(s)"));
    }

    #[test]
    fn manual_launch_never_auto_updates() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        app.config.auto_update_on_startup = true;

        let _ = app.update(Message::AutoUpdateDue);
        assert!(app.auto_update_handled, "the one-shot still settles");
        assert!(!app.is_running, "manual launch must not start a run");
    }

    #[test]
    fn auto_update_gate_skips_disabled_running_and_quitting_states() {
        let dir = tempfile::tempdir().unwrap();

        let mut disabled = startup_app(dir.path());
        disabled.config.auto_update_on_startup = false;
        let _ = disabled.update(Message::AutoUpdateDue);
        assert!(!disabled.is_running);

        let mut running = startup_app(dir.path());
        let _ = running.update(Message::UpdateAll);
        assert!(running.is_running);
        let _ = running.update(Message::AutoUpdateDue);
        assert!(running.is_running);
        assert!(running
            .log_store
            .text()
            .contains("skipped because an update is already running"));

        let mut quitting = startup_app(dir.path());
        quitting.pending_quit = true;
        let _ = quitting.update(Message::AutoUpdateDue);
        assert!(!quitting.is_running);

        let mut repeated = startup_app(dir.path());
        repeated.auto_update_handled = true;
        let _ = repeated.update(Message::AutoUpdateDue);
        assert!(!repeated.is_running);
    }

    #[test]
    fn clear_log_empties_panel_but_keeps_daily_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.add_log("something worth keeping on disk");
        let today = chrono::Local::now().date_naive();
        let path = app.log_store.daily_file_path(today);
        let before = fs::read_to_string(&path).unwrap();
        assert!(!before.is_empty());

        let _ = app.update(Message::ClearLog);

        // Panel now only holds the "cleared" notice; the file is untouched
        // apart from that notice being appended on the next write.
        assert!(app.log_store.text().contains("Log panel cleared"));
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("something worth keeping"));
    }

    #[test]
    fn single_update_of_disabled_project_still_starts() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        let beta_path = row_named(&app, "Beta").path.clone();
        let _ = app.update(Message::ToggleProjectEnabled(beta_path.clone(), false));
        assert!(!row_named(&app, "Beta").enabled);

        let _ = app.update(Message::UpdateSingle(beta_path));
        assert!(
            app.is_running,
            "explicit single update must run even when disabled"
        );
    }

    #[test]
    fn page_selection_defaults_to_projects_and_switches_pages() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        assert_eq!(app.page, Page::Projects);

        let _ = app.update(Message::PageSelected(Page::Settings));
        assert_eq!(app.page, Page::Settings);
        let _ = app.view();

        // Re-selecting the active page is a harmless no-op.
        let _ = app.update(Message::PageSelected(Page::Settings));
        assert_eq!(app.page, Page::Settings);

        let _ = app.update(Message::PageSelected(Page::Projects));
        assert_eq!(app.page, Page::Projects);
        let _ = app.view();
    }

    #[test]
    fn view_constructs_for_empty_populated_and_settings_states() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        let _ = app.view();
        let _ = app.update(Message::PageSelected(Page::Settings));
        let _ = app.view();
        let _ = app.update(Message::PageSelected(Page::Projects));
        let _ = app.view();

        // A completely empty app (no parents) must render its empty state.
        let empty = App::new_with(
            AppConfig::default(),
            dir.path().join("c2.json"),
            dir.path().join("data2"),
        );
        let _ = empty.view();
    }

    #[test]
    fn standalone_folder_outside_parent_becomes_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        assert_eq!(app.projects.len(), 2);

        // A working copy that lives outside the configured parent folder,
        // added individually via "Add Folder".
        let single = dir.path().join("elsewhere").join("Solo");
        fs::create_dir_all(single.join(".svn")).unwrap();
        assert!(app.config.add_standalone_folder(&single));
        app.rescan_projects();

        assert_eq!(app.projects.len(), 3);
        assert_eq!(row_named(&app, "Solo").path, single);
        let _ = app.view();
    }

    #[test]
    fn standalone_folder_without_svn_shows_error_not_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        let plain = dir.path().join("elsewhere").join("PlainSolo");
        fs::create_dir_all(&plain).unwrap();
        assert!(app.config.add_standalone_folder(&plain));
        app.rescan_projects();

        assert_eq!(
            app.projects.len(),
            2,
            "plain folder must not become a project"
        );
        assert!(
            app.scan_errors
                .iter()
                .any(|e| e.contains("Not an SVN working copy")),
            "errors: {:?}",
            app.scan_errors
        );
        let _ = app.view();
    }

    #[test]
    fn folder_added_both_ways_appears_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        // Alpha is already discovered through the parent folder; adding it
        // directly must not duplicate the row.
        let alpha = row_named(&app, "Alpha").path.clone();
        assert!(app.config.add_standalone_folder(&alpha));
        app.rescan_projects();

        assert_eq!(app.projects.len(), 2);
        assert_eq!(app.projects.iter().filter(|r| r.path == alpha).count(), 1);
    }

    #[test]
    fn remove_standalone_folder_clears_its_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        let single = dir.path().join("elsewhere").join("Solo");
        fs::create_dir_all(single.join(".svn")).unwrap();
        assert!(app.config.add_standalone_folder(&single));
        app.rescan_projects();
        assert_eq!(app.projects.len(), 3);

        let _ = app.update(Message::RemoveStandaloneFolder(single.clone()));

        assert!(app.config.standalone_folders.is_empty());
        assert_eq!(app.projects.len(), 2);
        assert!(!app.projects.iter().any(|r| r.path == single));
    }

    #[test]
    fn remove_parent_folder_clears_its_projects() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        let parent = app.config.parent_folders[0].clone();
        assert_eq!(app.projects.len(), 2);

        let _ = app.update(Message::RemoveParentFolder(parent));
        assert!(app.config.parent_folders.is_empty());
        assert!(app.projects.is_empty());
    }

    #[test]
    fn duplicate_parent_folder_is_rejected_without_dialog() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        let parent = app.config.parent_folders[0].clone();
        // add_parent_folder is the guard used by the dialog handler.
        assert!(!app.config.add_parent_folder(&parent));
        assert_eq!(app.config.parent_folders.len(), 1);
    }

    /// A fake available update used by the app-update state tests.
    fn fake_update() -> updater::UpdateInfo {
        updater::UpdateInfo {
            version: semver::Version::parse("9.9.9").unwrap(),
            tag: "v9.9.9".to_string(),
            portable_url: "https://example.invalid/svn-update-assistant.exe".to_string(),
            checksums_url: "https://example.invalid/SHA256SUMS.txt".to_string(),
            portable_size: Some(42),
            installer_url: None,
            installer_name: None,
            installer_size: None,
        }
    }

    #[test]
    fn app_update_install_is_blocked() {
        assert!(app_update_install_blocked(false, false, false, false));
        assert!(app_update_install_blocked(true, false, false, true));
        assert!(app_update_install_blocked(false, true, false, true));
        assert!(app_update_install_blocked(false, false, true, true));
        assert!(!app_update_install_blocked(false, false, false, true));
    }

    #[test]
    fn app_update_check_results_drive_status_and_availability() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        // The due message starts a check and marks the UI busy.
        let _ = app.update(Message::AppUpdateCheckDue);
        assert!(app.app_update_busy);
        assert!(app.app_update_status.contains("Checking"));

        // A found update becomes available and is logged.
        let _ = app.update(Message::AppUpdateChecked(Ok(Some(fake_update()))));
        assert!(!app.app_update_busy);
        assert_eq!(app.available_app_update.as_ref().unwrap().tag, "v9.9.9");
        assert!(app.app_update_status.contains("9.9.9"));
        assert!(app.log_store.text().contains("App update available"));

        // Up-to-date clears availability again.
        let _ = app.update(Message::AppUpdateChecked(Ok(None)));
        assert!(app.available_app_update.is_none());
        assert!(app.app_update_status.contains("up to date"));

        // A failed check is log-only and keeps the app otherwise untouched.
        let _ = app.update(Message::AppUpdateChecked(Err("network down".to_string())));
        assert!(app.app_update_status.contains("failed"));
        assert!(app.log_store.text().contains("network down"));
        assert!(!app.is_running);

        // The scheduled check respects the user toggle.
        app.config.auto_check_updates = false;
        let _ = app.update(Message::AppUpdateCheckDue);
        assert!(!app.app_update_busy);
    }

    #[test]
    fn app_update_install_blocked_while_running_or_without_update() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        // No available update: install is a no-op.
        let _ = app.update(Message::InstallAppUpdate);
        assert!(!app.app_update_busy);

        // While an SVN run is active the install must be refused and logged.
        app.available_app_update = Some(fake_update());
        app.config.tortoise_proc_path = std::env::current_exe().unwrap();
        let _ = app.update(Message::UpdateAll);
        assert!(app.is_running);
        let _ = app.update(Message::InstallAppUpdate);
        assert!(!app.app_update_busy, "no download may start during a run");
        assert!(app.log_store.text().contains("install blocked"));
        assert!(app
            .app_update_status
            .contains("Cannot install while an SVN update is running"));
    }

    #[test]
    fn app_update_download_failure_is_logged_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.app_update_busy = true;

        let _ = app.update(Message::AppUpdateDownloaded(Err(
            "checksum mismatch".to_string()
        )));

        assert!(!app.app_update_busy);
        assert!(app.app_update_status.contains("download failed"));
        assert!(app.log_store.text().contains("checksum mismatch"));
    }

    #[test]
    fn auto_check_updates_toggle_persists_and_settings_render() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        assert!(app.config.auto_check_updates);

        let _ = app.update(Message::AutoCheckUpdatesToggled(false));
        assert!(!app.config.auto_check_updates);
        assert!(
            !AppConfig::load_from(&app.config_path)
                .unwrap()
                .auto_check_updates
        );

        // The Updates section (with install row states) renders on Settings.
        app.available_app_update = Some(fake_update());
        let _ = app.update(Message::PageSelected(Page::Settings));
        let _ = app.view();
        app.is_running = true;
        let _ = app.view();
        app.is_running = false;
        let _ = app.view();
    }

    #[test]
    fn timestamp_and_duration_formatting() {
        assert_eq!(
            shorten_timestamp("2026-12-11T10:00:00+07:00"),
            "2026-12-11 10:00"
        );
        assert_eq!(format_duration(None), "-");
        assert_eq!(format_duration(Some(1500)), "1.5s");
        assert_eq!(format_duration(Some(0)), "0.0s");
    }
}
