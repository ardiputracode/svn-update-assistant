#![windows_subsystem = "windows"]

/**
 * Purpose: The GUI shell of SVN Update Assistant, rebuilt on winit +
 * tiny-skia (software rasterizer) replacing Iced.
 * Responsibility: Creating the window, running the event loop, painting
 * with tiny-skia, presenting via softbuffer.
 * Flow: `main` creates the winit event loop, then runs `event_loop.run_app`
 * with an `ApplicationHandler`. The handler creates the window on `resumed`,
 * paints on `about_to_wait`, and handles input on `window_event`.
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
mod ui;

use crate::ui::drawing::{color, Fonts};
use crate::ui::layout::{dispatch_event, dispatch_keyboard, layout_tree, node_size, paint_tree, WidgetNode};
use crate::ui::widget::{ButtonKind, Event, Key as UiKey, Point, Text, WidgetEvent, WidgetKey};
use config::{AppConfig, NotificationMode, WebhookPlatform};
use log::LogStore;
use raw_window_handle::{DisplayHandle, HasDisplayHandle};
use runner::{ProjectStatus, ProjectTask, RunRequest, RunSummary, WorkerEvent};
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tray::TrayAction;
use winit::application::ApplicationHandler;
use winit::event::*;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

const WINDOW_WIDTH: u32 = 1150;
const WINDOW_HEIGHT: u32 = 760;

const AUTO_UPDATE_DELAY: std::time::Duration = std::time::Duration::from_secs(60);
const APP_UPDATE_CHECK_DELAY: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Debug, Clone, Copy, Default)]
struct LaunchOptions {
    autostart_launch: bool,
    start_hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseBehavior {
    HideToTray,
    Exit,
}

fn close_behavior(tray_active: bool, minimize_to_tray_on_close: bool) -> CloseBehavior {
    if tray_active && minimize_to_tray_on_close {
        CloseBehavior::HideToTray
    } else {
        CloseBehavior::Exit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Projects,
    Settings,
}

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
    fn display_name(&self) -> String {
        match &self.label {
            Some(label) if !label.trim().is_empty() => format!("{label} ({})", self.name),
            _ => self.name.clone(),
        }
    }
}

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
        [Self::All, Self::Enabled, Self::Disabled, Self::Succeeded, Self::Failed]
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

enum AppUpdateCommand {
    CheckLatest,
    DownloadVerified(updater::UpdateInfo),
}

/// Result of a background app-update job, sent back to the UI thread.
enum AppUpdateResult {
    Checked(Result<Option<updater::UpdateInfo>, String>),
    Downloaded(Result<updater::DownloadedUpdate, String>),
}

/// A toast/webhook side effect executed on the background thread so it
/// never blocks the UI or aborts a run. Results return through the
/// side-effect result channel as `AppMessage::SideEffectDone`.
enum SideEffectCommand {
    NotifyProject {
        mode: NotificationMode,
        name: String,
        status: ProjectStatus,
        duration_ms: u64,
        settings: config::WebhookSettings,
        payload: webhook::WebhookPayload,
    },
    NotifySummary {
        mode: NotificationMode,
        summary: RunSummary,
        settings: config::WebhookSettings,
        payload: webhook::WebhookPayload,
    },
    Toast {
        title: String,
        body: String,
        success_message: String,
    },
    TestWebhook {
        settings: config::WebhookSettings,
        payload: webhook::WebhookPayload,
    },
}

enum AppMessage {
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
    TestWebhook,
    AutoStartToggled(bool),
    StartMinimizedToggled(bool),
    MinimizeToTrayToggled(bool),
    AutoUpdateOnStartupToggled(bool),
    RetentionChanged(String),
    RetentionSubmitted,
    CopyLog,
    ExportLog,
    ClearLog,
    StickToBottomToggled(bool),
    WindowCloseRequested,
    TrayAction(TrayAction),
    AutoUpdateDue,
    AppUpdateCheckDue,
    CheckUpdatesNow,
    AppUpdateChecked(Result<Option<updater::UpdateInfo>, String>),
    InstallAppUpdate,
    AppUpdateDownloaded(Result<updater::DownloadedUpdate, String>),
    AutoCheckUpdatesToggled(bool),
    WorkerProgress(WorkerEvent),
    SideEffectDone(Result<String, String>),
}

fn app_update_install_blocked(
    is_running: bool,
    pending_quit: bool,
    update_busy: bool,
    has_update: bool,
) -> bool {
    is_running || pending_quit || update_busy || !has_update
}

fn format_duration(duration_ms: Option<u64>) -> String {
    match duration_ms {
        Some(ms) => format!("{:.1}s", ms as f64 / 1000.0),
        None => "-".to_string(),
    }
}

fn shorten_timestamp(rfc3339: &str) -> String {
    let compact = rfc3339.replace('T', " ");
    compact.chars().take(16).collect()
}

struct AppState {
    config: AppConfig,
    config_path: PathBuf,
    projects: Vec<ProjectRow>,
    scan_errors: Vec<String>,
    search: String,
    status_filter: StatusFilter,
    page: Page,
    tortoise_path_text: String,
    webhook_url_text: String,
    webhook_project_events: bool,
    webhook_run_events: bool,
    retention_text: String,
    log_store: LogStore,
    is_running: bool,
    cancel_flag: Arc<AtomicBool>,
    run_trigger: String,
    stick_to_bottom: bool,
    status_message: String,
    launch: LaunchOptions,
    tray: Option<tray::Tray>,
    pending_quit: bool,
    tray_hint_shown: bool,
    auto_update_handled: bool,
    available_app_update: Option<updater::UpdateInfo>,
    app_update_busy: bool,
    app_update_status: String,
    autostart_sync: fn(bool) -> Result<(), String>,
    window_size: crate::ui::widget::Size,
    worker_cmd_tx: mpsc::UnboundedSender<worker::WorkerCommand>,
    worker_event_tx: mpsc::Sender<WorkerEvent>,
    worker_event_rx: mpsc::Receiver<WorkerEvent>,
    app_update_cmd_tx: mpsc::UnboundedSender<AppUpdateCommand>,
    fonts: Fonts,
    // Persistent widget interaction state (widgets are rebuilt each
    // frame, so hover/press/focus/carets/dropdown/scroll live here).
    hovered_widget: Option<WidgetKey>,
    pressed_widget: Option<WidgetKey>,
    focused_widget: Option<WidgetKey>,
    text_cursors: HashMap<WidgetKey, usize>,
    opened_picklist: Option<WidgetKey>,
    picklist_hover: Option<usize>,
    parents_scroll: f32,
    projects_scroll: f32,
    log_scroll: f32,
    settings_scroll: f32,
    // Background side-effect execution and result channels.
    side_effect_cmd_tx: mpsc::UnboundedSender<SideEffectCommand>,
    side_effect_result_rx: mpsc::Receiver<Result<String, String>>,
    app_update_result_rx: mpsc::Receiver<AppUpdateResult>,
    tray_event_rx: Option<mpsc::UnboundedReceiver<TrayAction>>,
    /// Set by hide/show handlers; consumed by the window owner each frame.
    window_visible_request: Option<bool>,
    /// A quit was requested and the run has stopped (or never started);
    /// the window owner exits the event loop when this is set.
    quit_requested: bool,
}

impl AppState {
    /// Builds the app state, scans the configured folders, replays the
    /// boot log lines (config load outcome, counts, missing-exe warning,
    /// tray/autostart/self-update housekeeping) that the Iced `boot`
    /// function used to emit, and initializes interaction state.
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: AppConfig,
        config_path: PathBuf,
        data_dir: PathBuf,
        launch: LaunchOptions,
        load_error: Option<String>,
        worker_cmd_tx: mpsc::UnboundedSender<worker::WorkerCommand>,
        worker_event_tx: mpsc::Sender<WorkerEvent>,
        worker_event_rx: mpsc::Receiver<WorkerEvent>,
        app_update_cmd_tx: mpsc::UnboundedSender<AppUpdateCommand>,
        side_effect_cmd_tx: mpsc::UnboundedSender<SideEffectCommand>,
        side_effect_result_rx: mpsc::Receiver<Result<String, String>>,
        app_update_result_rx: mpsc::Receiver<AppUpdateResult>,
        fonts: Fonts,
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
            log_store: LogStore::new(&data_dir, retention_days),
            is_running: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            run_trigger: String::new(),
            stick_to_bottom: true,
            status_message: String::new(),
            launch,
            tray: None,
            pending_quit: false,
            tray_hint_shown: false,
            auto_update_handled: false,
            available_app_update: None,
            app_update_busy: false,
            app_update_status: "Not checked yet.".to_string(),
            autostart_sync: autostart::sync_enabled,
            window_size: crate::ui::widget::Size::new(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32),
            worker_cmd_tx,
            worker_event_tx,
            worker_event_rx,
            app_update_cmd_tx,
            fonts,
            hovered_widget: None,
            pressed_widget: None,
            focused_widget: None,
            text_cursors: HashMap::new(),
            opened_picklist: None,
            picklist_hover: None,
            parents_scroll: 0.0,
            projects_scroll: 0.0,
            log_scroll: 0.0,
            settings_scroll: 0.0,
            side_effect_cmd_tx,
            side_effect_result_rx,
            app_update_result_rx,
            tray_event_rx: None,
            window_visible_request: None,
            quit_requested: false,
        };
        app.rescan_projects();

        // Boot log lines (parity with the Iced boot sequence).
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
                app.tray_event_rx = Some(tray::spawn_event_forwarder());
            }
            Err(err) => {
                // Without a tray, close requests must keep exiting the app.
                app.add_log(&format!(
                    "System tray unavailable ({err}); the window will not hide."
                ));
            }
        }

        // A moved exe leaves a stale Run value behind; rewrite it here so
        // the next logon starts the app from its current location.
        if app.config.auto_start {
            if let Err(err) = autostart::heal_if_enabled(true) {
                app.add_log(&format!(
                    "Could not refresh the Windows startup entry: {err}"
                ));
            }
        }

        // Refresh the installer display version for installer-managed
        // copies (a no-op for portable copies).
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
        if launch.autostart_launch && app.config.auto_update_on_startup {
            app.add_log(&format!(
                "Startup auto-update scheduled in {} seconds.",
                AUTO_UPDATE_DELAY.as_secs()
            ));
        }
        if app.config.auto_check_updates {
            app.add_log(&format!(
                "App update check scheduled in {} seconds.",
                APP_UPDATE_CHECK_DELAY.as_secs()
            ));
        }
        // A hidden start without a tray would be unreachable; the window
        // owner forces the window visible in that case.
        app
    }

    fn add_log(&mut self, line: &str) {
        if let Err(err) = self.log_store.append(line) {
            self.status_message = err;
        }
    }

    fn persist(&mut self) {
        if let Err(err) = self.config.save_to(&self.config_path) {
            self.status_message = format!("Could not save settings: {err}");
        }
    }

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

    fn rescan_projects(&mut self) {
        self.config.prune_missing_projects();
        let previous: HashMap<PathBuf, ProjectRow> = self
            .projects
            .drain(..)
            .map(|row| (row.path.clone(), row))
            .collect();
        let mut errors = Vec::new();
        let mut rows = Vec::new();
        let mut seen_paths: HashSet<PathBuf> = HashSet::new();
        for outcome in scanner::scan_all(&self.config.parent_folders, &self.config.standalone_folders)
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

    fn start_run(&mut self, targets: Vec<ProjectTask>, trigger: &str) {
        if self.is_running {
            return;
        }
        if !self.config.tortoise_proc_path.is_file() {
            let message = format!(
                "TortoiseProc.exe not found at: {}",
                self.config.tortoise_proc_path.display()
            );
            self.add_log(&message);
            self.status_message = message;
            return;
        }
        if targets.is_empty() {
            self.add_log("No projects to update (nothing enabled or visible).");
            self.status_message = "No projects to update.".to_string();
            return;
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
        let _ = self.worker_cmd_tx.send(worker::WorkerCommand::StartRun {
            request,
            cancel,
            event_tx: self.worker_event_tx.clone(),
        });
    }

    fn tasks_from(rows: &[&ProjectRow]) -> Vec<ProjectTask> {
        rows.iter()
            .map(|row| ProjectTask {
                name: row.display_name(),
                path: row.path.clone(),
            })
            .collect()
    }

    fn handle_worker_event(&mut self, event: WorkerEvent) {
        match &event {
            WorkerEvent::ProjectStarted { name, path } => {
                if self.row_mut(path).is_none() {
                    if let Some(row) = self.projects.iter_mut().find(|row| row.name == *name) {
                        row.status = RowStatus::Running;
                    }
                } else if let Some(row) = self.row_mut(path) {
                    row.status = RowStatus::Running;
                }
            }
            WorkerEvent::LogLine(line) => {
                self.add_log(line);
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
                self.project_side_effects(&event);
            }
            WorkerEvent::RunFinished {
                summary,
                cancelled,
                ..
            } => {
                self.is_running = false;
                let prefix = if *cancelled { "Run stopped" } else { "Run finished" };
                self.status_message = format!("{prefix}: {}", summary.describe());
                self.run_side_effects(&event);
                if self.pending_quit {
                    self.pending_quit = false;
                    self.quit_requested = true;
                }
            }
        }
    }

    /// Queues the toast + webhook side effects of one finished project
    /// on the background thread; failures are only logged, never abort
    /// the run.
    fn project_side_effects(&mut self, event: &WorkerEvent) {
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
            return;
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
            return;
        }
        let _ = self.side_effect_cmd_tx.send(SideEffectCommand::NotifyProject {
            mode,
            name: name.clone(),
            status: *status,
            duration_ms: *duration_ms,
            settings: self.config.webhook.clone(),
            payload,
        });
    }

    /// Queues the summary toast + webhook side effects of a finished run.
    fn run_side_effects(&mut self, event: &WorkerEvent) {
        let WorkerEvent::RunFinished {
            summary,
            cancelled,
            started_at,
            finished_at,
            duration_ms,
            ..
        } = event
        else {
            return;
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
            return;
        }
        let _ = self.side_effect_cmd_tx.send(SideEffectCommand::NotifySummary {
            mode,
            summary: *summary,
            settings: self.config.webhook.clone(),
            payload,
        });
    }

    fn row_mut(&mut self, path: &Path) -> Option<&mut ProjectRow> {
        self.projects.iter_mut().find(|row| row.path == path)
    }

    fn start_app_update_check(&mut self) {
        if self.app_update_busy {
            return;
        }
        self.app_update_busy = true;
        self.app_update_status = "Checking for updates...".to_string();
        let _ = self.app_update_cmd_tx.send(AppUpdateCommand::CheckLatest);
    }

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

    fn hide_window(&mut self) {
        self.window_visible_request = Some(false);
        if !self.tray_hint_shown {
            self.tray_hint_shown = true;
            self.add_log(
                "Minimized to the system tray. Use the tray icon to show or quit the app.",
            );
            self.status_message = "Running in the system tray.".to_string();
        }
    }

    fn show_window(&mut self) {
        self.window_visible_request = Some(true);
        self.status_message = "Back from the system tray.".to_string();
    }

    fn request_quit(&mut self) {
        if self.is_running {
            self.pending_quit = true;
            self.cancel_flag
                .store(true, std::sync::atomic::Ordering::SeqCst);
            self.add_log("Quit requested; stopping the current update before exiting.");
            self.status_message = "Stopping before quit...".to_string();
        } else {
            // Idle: the window owner exits the event loop on this flag.
            self.quit_requested = true;
        }
    }

    fn handle_message(&mut self, msg: AppMessage) {
        match msg {
            AppMessage::AddParentFolder => {
                if self.is_running {
                    return;
                }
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
            }
            AppMessage::RemoveParentFolder(parent) => {
                if self.is_running {
                    return;
                }
                self.config.parent_folders.retain(|p| p != &parent);
                self.persist();
                self.rescan_projects();
                self.add_log(&format!("Removed parent folder: {}", parent.display()));
            }
            AppMessage::AddStandaloneFolder => {
                if self.is_running {
                    return;
                }
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Select a single SVN working-copy folder")
                    .pick_folder()
                {
                    if self.projects.iter().any(|row| row.path == folder) {
                        self.status_message = "That folder is already in the project list.".to_string();
                    } else if self.config.add_standalone_folder(&folder) {
                        self.persist();
                        self.rescan_projects();
                        if self.projects.iter().any(|row| row.path == folder) {
                            self.add_log(&format!("Added single folder: {}", folder.display()));
                            self.status_message = "Folder added.".to_string();
                        } else {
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
            }
            AppMessage::RemoveStandaloneFolder(folder) => {
                if self.is_running {
                    return;
                }
                self.config.standalone_folders.retain(|p| p != &folder);
                self.persist();
                self.rescan_projects();
                self.add_log(&format!("Removed single folder: {}", folder.display()));
            }
            AppMessage::Rescan => {
                if !self.is_running {
                    self.rescan_projects();
                    self.add_log(&format!(
                        "Rescan done: {} project(s), {} error(s)",
                        self.projects.len(),
                        self.scan_errors.len()
                    ));
                }
            }
            AppMessage::ToggleProjectEnabled(path, enabled) => {
                if self.is_running {
                    return;
                }
                if let Some(row) = self.row_mut(&path) {
                    row.enabled = enabled;
                }
                self.config.set_project_enabled(&path, enabled);
                self.persist();
            }
            AppMessage::UpdateAll => {
                let enabled: Vec<&ProjectRow> =
                    self.projects.iter().filter(|row| row.enabled).collect();
                let targets = Self::tasks_from(&enabled);
                self.start_run(targets, "toolbar");
            }
            AppMessage::UpdateSelected => {
                let visible: Vec<&ProjectRow> = self
                    .visible_projects()
                    .into_iter()
                    .filter(|row| row.enabled)
                    .collect();
                let targets = Self::tasks_from(&visible);
                self.start_run(targets, "selected");
            }
            AppMessage::UpdateSingle(path) => {
                let target = self
                    .projects
                    .iter()
                    .find(|row| row.path == path)
                    .map(|row| ProjectTask {
                        name: row.display_name(),
                        path: row.path.clone(),
                    });
                if let Some(task) = target {
                    self.start_run(vec![task], "single project");
                }
            }
            AppMessage::Stop => {
                if self.is_running {
                    self.cancel_flag
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    self.add_log("Stop requested; terminating the current update process...");
                    self.status_message = "Stopping...".to_string();
                }
            }
            AppMessage::PageSelected(page) => {
                self.page = page;
            }
            AppMessage::SearchChanged(value) => {
                self.search = value;
            }
            AppMessage::StatusFilterChanged(filter) => {
                self.status_filter = filter;
            }
            AppMessage::BrowseTortoisePath => {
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
            }
            AppMessage::TortoisePathChanged(value) => {
                self.tortoise_path_text = value;
            }
            AppMessage::TortoisePathSubmitted => {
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
            }
            AppMessage::NotificationModeChanged(mode) => {
                self.config.notification_mode = mode;
                self.persist();
                self.add_log(&format!("Notification mode: {}", mode.label()));
            }
            AppMessage::WebhookEnabledToggled(enabled) => {
                self.config.webhook.enabled = enabled;
                self.persist();
            }
            AppMessage::WebhookPlatformChanged(platform) => {
                self.config.webhook.platform = platform;
                self.persist();
                self.add_log(&format!("Webhook platform: {}", platform.label()));
            }
            AppMessage::WebhookUrlChanged(value) => {
                self.webhook_url_text = value;
            }
            AppMessage::WebhookUrlSubmitted => {
                self.config.webhook.url = self.webhook_url_text.trim().to_string();
                self.persist();
            }
            AppMessage::TestWebhook => {
                let mut settings = self.config.webhook.clone();
                settings.url = self.webhook_url_text.trim().to_string();
                if settings.url.is_empty() {
                    self.add_log("Test webhook aborted: the webhook URL is empty.");
                    return;
                }
                settings.enabled = true;
                if !settings
                    .events
                    .iter()
                    .any(|event| event == webhook::EVENT_RUN_FINISHED)
                {
                    settings.events.push(webhook::EVENT_RUN_FINISHED.to_string());
                }
                let destination = if settings.platform == WebhookPlatform::Discord {
                    "Discord webhook URL (hidden)".to_string()
                } else {
                    settings.url.clone()
                };
                self.add_log(&format!("Sending test webhook to {destination} ..."));
                let _ = self.side_effect_cmd_tx.send(SideEffectCommand::TestWebhook {
                    settings,
                    payload: webhook::WebhookPayload::test("settings-test"),
                });
            }
            AppMessage::WebhookProjectToggled(enabled) => {
                self.webhook_project_events = enabled;
                self.sync_webhook_events();
                self.persist();
            }
            AppMessage::WebhookRunToggled(enabled) => {
                self.webhook_run_events = enabled;
                self.sync_webhook_events();
                self.persist();
            }
            AppMessage::AutoStartToggled(enabled) => {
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
            }
            AppMessage::StartMinimizedToggled(enabled) => {
                self.config.start_minimized = enabled;
                self.persist();
                self.add_log(&format!(
                    "Start minimized {} (applies on the next launch).",
                    if enabled { "enabled" } else { "disabled" }
                ));
            }
            AppMessage::MinimizeToTrayToggled(enabled) => {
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
            }
            AppMessage::AutoUpdateOnStartupToggled(enabled) => {
                self.config.auto_update_on_startup = enabled;
                self.persist();
                self.add_log(&format!(
                    "Auto-update on startup {}.",
                    if enabled { "enabled" } else { "disabled" }
                ));
            }
            AppMessage::RetentionChanged(value) => {
                self.retention_text = value;
            }
            AppMessage::RetentionSubmitted => {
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
            }
            AppMessage::CopyLog => {
                let text = self.log_store.text();
                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                    let _ = clipboard.set_text(text);
                }
            }
            AppMessage::ExportLog => {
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
                            self.add_log(&format!(
                                "Log export failed ({}): {err}",
                                path.display()
                            ));
                        }
                    }
                }
            }
            AppMessage::ClearLog => {
                self.log_store.clear_panel();
                self.add_log("Log panel cleared (daily log files are kept on disk).");
            }
            AppMessage::StickToBottomToggled(value) => {
                self.stick_to_bottom = value;
            }
            AppMessage::WindowCloseRequested => {
                if self.pending_quit {
                    std::process::exit(0);
                }
                match close_behavior(self.tray.is_some(), self.config.minimize_to_tray_on_close) {
                    CloseBehavior::HideToTray => self.hide_window(),
                    CloseBehavior::Exit => self.request_quit(),
                }
            }
            AppMessage::TrayAction(action) => match action {
                TrayAction::Show => self.show_window(),
                TrayAction::Quit => self.request_quit(),
            },
            AppMessage::AutoUpdateDue => {
                if self.auto_update_handled {
                    return;
                }
                self.auto_update_handled = true;
                if !self.launch.autostart_launch || !self.config.auto_update_on_startup {
                    return;
                }
                if self.is_running {
                    self.add_log("Startup auto-update skipped because an update is already running.");
                    return;
                }
                if self.pending_quit {
                    return;
                }
                self.add_log("Startup auto-update is due; starting enabled projects.");
                let enabled: Vec<&ProjectRow> =
                    self.projects.iter().filter(|row| row.enabled).collect();
                let targets = Self::tasks_from(&enabled);
                self.start_run(targets, "startup");
            }
            AppMessage::AppUpdateCheckDue => {
                if self.config.auto_check_updates {
                    self.start_app_update_check();
                }
            }
            AppMessage::CheckUpdatesNow => self.start_app_update_check(),
            AppMessage::AppUpdateChecked(result) => {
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
                        let _ =
                            self.side_effect_cmd_tx.send(SideEffectCommand::Toast {
                                title: "SVN Update Assistant".to_string(),
                                body: format!(
                                    "Version {} is available. Open Settings to install.",
                                    info.version
                                ),
                                success_message: "App update toast sent".to_string(),
                            });
                    }
                    Ok(None) => {
                        self.available_app_update = None;
                        self.app_update_status =
                            format!("You are up to date (v{}).", env!("CARGO_PKG_VERSION"));
                        self.add_log("App update check: no newer version available.");
                    }
                    Err(err) => {
                        self.app_update_status = "Update check failed (see log).".to_string();
                        self.add_log(&format!("App update check failed: {err}"));
                    }
                }
            }
            AppMessage::InstallAppUpdate => {
                if self.is_running {
                    self.add_log(
                        "App update install blocked: an SVN update is running. Stop it first.",
                    );
                    self.app_update_status =
                        "Cannot install while an SVN update is running.".to_string();
                    return;
                }
                if app_update_install_blocked(
                    self.is_running,
                    self.pending_quit,
                    self.app_update_busy,
                    self.available_app_update.is_some(),
                ) {
                    return;
                }
                let info = self.available_app_update.clone().expect("checked above");
                self.app_update_busy = true;
                self.app_update_status = format!("Downloading version {}...", info.version);
                self.add_log(&format!(
                    "Downloading app update version {} (SHA-256 verification included).",
                    info.version
                ));
                let _ = self.app_update_cmd_tx.send(AppUpdateCommand::DownloadVerified(info));
            }
            AppMessage::AppUpdateDownloaded(result) => {
                self.app_update_busy = false;
                match result {
                    Ok(downloaded) => {
                        if downloaded.via_installer {
                            self.add_log("App update downloaded and verified; launching the installer.");
                        } else {
                            self.add_log("App update downloaded and verified; installing.");
                        }
                        self.app_update_status = "Installing update...".to_string();
                        match updater::apply_update(&downloaded, self.launch.autostart_launch) {
                            Ok(()) => std::process::exit(0),
                            Err(err) => {
                                self.app_update_status =
                                    "Update install failed (see log).".to_string();
                                self.add_log(&format!("App update install failed: {err}"));
                            }
                        }
                    }
                    Err(err) => {
                        self.app_update_status = "Update download failed (see log).".to_string();
                        self.add_log(&format!("App update download failed: {err}"));
                    }
                }
            }
            AppMessage::AutoCheckUpdatesToggled(enabled) => {
                self.config.auto_check_updates = enabled;
                self.persist();
                self.add_log(&format!(
                    "Automatically check for app updates {}.",
                    if enabled { "enabled" } else { "disabled" }
                ));
            }
            AppMessage::WorkerProgress(event) => {
                self.handle_worker_event(event);
            }
            AppMessage::SideEffectDone(result) => match result {
                Ok(message) => {
                    if !message.is_empty() {
                        self.add_log(&message);
                    }
                }
                Err(err) => {
                    self.add_log(&format!("Notification/webhook problem: {err}"));
                }
            },
        }
    }

    /// Applies one widget event: updates persistent interaction state
    /// (hover/press/focus/caret/dropdown/scroll) and translates action
    /// events into `AppMessage`s for `handle_message`. Returns true when
    /// anything changed and a repaint is warranted.
    fn apply_widget_event(&mut self, event: WidgetEvent) -> bool {
        match event {
            WidgetEvent::None => false,
            WidgetEvent::HoverChanged(key, option) => {
                if key == WidgetKey::None {
                    return false;
                }
                let changed = self.hovered_widget.as_ref() != Some(&key);
                self.hovered_widget = Some(key.clone());
                self.picklist_hover = if self.opened_picklist.as_ref() == Some(&key) {
                    option
                } else {
                    None
                };
                changed || self.opened_picklist.as_ref() == Some(&key)
            }
            WidgetEvent::WidgetPressed(key) => {
                self.pressed_widget = Some(key);
                true
            }
            WidgetEvent::TextInputFocused(key, caret) => {
                self.focused_widget = Some(key.clone());
                self.text_cursors.insert(key, caret);
                true
            }
            WidgetEvent::TextInputChanged(key, value, caret) => {
                self.text_cursors.insert(key.clone(), caret);
                let message = match &key {
                    WidgetKey::SearchInput => Some(AppMessage::SearchChanged(value)),
                    WidgetKey::TortoisePathInput => Some(AppMessage::TortoisePathChanged(value)),
                    WidgetKey::WebhookUrlInput => Some(AppMessage::WebhookUrlChanged(value)),
                    WidgetKey::RetentionInput => Some(AppMessage::RetentionChanged(value)),
                    _ => None,
                };
                if let Some(message) = message {
                    self.handle_message(message);
                }
                true
            }
            WidgetEvent::TextInputSubmitted(key) => {
                let message = match &key {
                    WidgetKey::TortoisePathInput => Some(AppMessage::TortoisePathSubmitted),
                    WidgetKey::WebhookUrlInput => Some(AppMessage::WebhookUrlSubmitted),
                    WidgetKey::RetentionInput => Some(AppMessage::RetentionSubmitted),
                    _ => None,
                };
                if let Some(message) = message {
                    self.handle_message(message);
                }
                true
            }
            WidgetEvent::ButtonPressed(key) => {
                let message = match key {
                    WidgetKey::Stop => Some(AppMessage::Stop),
                    WidgetKey::ProjectsTab => Some(AppMessage::PageSelected(Page::Projects)),
                    WidgetKey::SettingsTab => Some(AppMessage::PageSelected(Page::Settings)),
                    WidgetKey::AddParentFolder => Some(AppMessage::AddParentFolder),
                    WidgetKey::AddStandaloneFolder => Some(AppMessage::AddStandaloneFolder),
                    WidgetKey::Rescan => Some(AppMessage::Rescan),
                    WidgetKey::UpdateAll => Some(AppMessage::UpdateAll),
                    WidgetKey::UpdateSelected => Some(AppMessage::UpdateSelected),
                    WidgetKey::RemoveParentFolder(path) => {
                        Some(AppMessage::RemoveParentFolder(path))
                    }
                    WidgetKey::RemoveStandaloneFolder(path) => {
                        Some(AppMessage::RemoveStandaloneFolder(path))
                    }
                    WidgetKey::ProjectUpdate(path) => Some(AppMessage::UpdateSingle(path)),
                    WidgetKey::CopyLog => Some(AppMessage::CopyLog),
                    WidgetKey::ExportLog => Some(AppMessage::ExportLog),
                    WidgetKey::ClearLog => Some(AppMessage::ClearLog),
                    WidgetKey::BrowseTortoisePath => Some(AppMessage::BrowseTortoisePath),
                    WidgetKey::TestWebhook => Some(AppMessage::TestWebhook),
                    WidgetKey::CheckUpdatesNow => Some(AppMessage::CheckUpdatesNow),
                    WidgetKey::InstallUpdate => Some(AppMessage::InstallAppUpdate),
                    _ => None,
                };
                match message {
                    Some(message) => {
                        self.handle_message(message);
                        true
                    }
                    None => false,
                }
            }
            WidgetEvent::CheckboxToggled(key, value) => {
                let message = match key {
                    WidgetKey::ProjectEnabled(path) => {
                        Some(AppMessage::ToggleProjectEnabled(path, value))
                    }
                    WidgetKey::StickToBottom => Some(AppMessage::StickToBottomToggled(value)),
                    WidgetKey::WebhookEnabled => Some(AppMessage::WebhookEnabledToggled(value)),
                    WidgetKey::WebhookProjectEvents => {
                        Some(AppMessage::WebhookProjectToggled(value))
                    }
                    WidgetKey::WebhookRunEvents => Some(AppMessage::WebhookRunToggled(value)),
                    WidgetKey::AutoStart => Some(AppMessage::AutoStartToggled(value)),
                    WidgetKey::StartMinimized => Some(AppMessage::StartMinimizedToggled(value)),
                    WidgetKey::MinimizeToTray => Some(AppMessage::MinimizeToTrayToggled(value)),
                    WidgetKey::AutoUpdateOnStartup => {
                        Some(AppMessage::AutoUpdateOnStartupToggled(value))
                    }
                    WidgetKey::AutoCheckUpdates => {
                        Some(AppMessage::AutoCheckUpdatesToggled(value))
                    }
                    _ => None,
                };
                match message {
                    Some(message) => {
                        self.handle_message(message);
                        true
                    }
                    None => false,
                }
            }
            WidgetEvent::PickListChanged(key, index) => {
                self.opened_picklist = None;
                self.picklist_hover = None;
                let message = match &key {
                    WidgetKey::StatusFilter => StatusFilter::all()
                        .get(index)
                        .map(|f| AppMessage::StatusFilterChanged(*f)),
                    WidgetKey::NotificationMode => NotificationMode::all()
                        .get(index)
                        .map(|m| AppMessage::NotificationModeChanged(*m)),
                    WidgetKey::WebhookPlatform => WebhookPlatform::all()
                        .get(index)
                        .map(|p| AppMessage::WebhookPlatformChanged(*p)),
                    _ => None,
                };
                if let Some(message) = message {
                    self.handle_message(message);
                }
                true
            }
            WidgetEvent::PickListToggled(key, opened) => {
                self.opened_picklist = if opened { Some(key) } else { None };
                self.picklist_hover = None;
                true
            }
            WidgetEvent::PickListClosed(key) => {
                if self.opened_picklist.as_ref() == Some(&key) {
                    self.opened_picklist = None;
                    self.picklist_hover = None;
                }
                true
            }
            WidgetEvent::Scrolled(key, offset) => {
                match &key {
                    WidgetKey::ParentsScroll => self.parents_scroll = offset,
                    WidgetKey::ProjectsScroll => self.projects_scroll = offset,
                    WidgetKey::LogScroll => self.log_scroll = offset,
                    WidgetKey::SettingsScroll => self.settings_scroll = offset,
                    _ => {}
                }
                true
            }
        }
    }

    /// Builds a button leaf with hover/press state injected from the
    /// persistent interaction state.
    fn ui_button(
        &self,
        key: WidgetKey,
        label: impl Into<String>,
        kind: ButtonKind,
        enabled: bool,
    ) -> WidgetNode {
        WidgetNode::Leaf(Box::new(
            crate::ui::widget::Button::new(label)
                .id(key.clone())
                .kind(kind)
                .enabled(enabled)
                .hovered(enabled && self.hovered_widget.as_ref() == Some(&key))
                .pressed(enabled && self.pressed_widget.as_ref() == Some(&key)),
        ))
    }

    /// Builds a checkbox leaf with hover/press state injected.
    fn ui_checkbox(
        &self,
        key: WidgetKey,
        label: impl Into<String>,
        checked: bool,
        enabled: bool,
    ) -> WidgetNode {
        WidgetNode::Leaf(Box::new(
            crate::ui::widget::Checkbox::new(label)
                .id(key.clone())
                .checked(checked)
                .enabled(enabled)
                .hovered(enabled && self.hovered_widget.as_ref() == Some(&key))
                .pressed(enabled && self.pressed_widget.as_ref() == Some(&key)),
        ))
    }

    /// Builds a fill-width text input leaf with focus/caret injected.
    fn ui_text_input(
        &self,
        key: WidgetKey,
        placeholder: impl Into<String>,
        value: &str,
    ) -> WidgetNode {
        let char_count = value.chars().count();
        let cursor = self
            .text_cursors
            .get(&key)
            .copied()
            .unwrap_or(char_count)
            .min(char_count);
        WidgetNode::Leaf(Box::new(
            crate::ui::widget::TextInput::new(placeholder, value.to_string())
                .id(key.clone())
                .fill_width()
                .cursor(cursor)
                .focused(self.focused_widget.as_ref() == Some(&key))
                .hovered(self.hovered_widget.as_ref() == Some(&key)),
        ))
    }

    /// Builds a fixed-width text input leaf (settings fields).
    fn ui_text_input_width(
        &self,
        key: WidgetKey,
        placeholder: impl Into<String>,
        value: &str,
        width: f32,
    ) -> WidgetNode {
        let char_count = value.chars().count();
        let cursor = self
            .text_cursors
            .get(&key)
            .copied()
            .unwrap_or(char_count)
            .min(char_count);
        WidgetNode::Leaf(Box::new(
            crate::ui::widget::TextInput::new(placeholder, value.to_string())
                .id(key.clone())
                .width(width)
                .cursor(cursor)
                .focused(self.focused_widget.as_ref() == Some(&key))
                .hovered(self.hovered_widget.as_ref() == Some(&key)),
        ))
    }

    /// Builds a pick-list leaf with open/hover state injected.
    fn ui_picklist(
        &self,
        key: WidgetKey,
        options: Vec<String>,
        selected: usize,
        placeholder: impl Into<String>,
        width: f32,
    ) -> WidgetNode {
        let opened = self.opened_picklist.as_ref() == Some(&key);
        WidgetNode::Leaf(Box::new(
            crate::ui::widget::PickList::new(options, selected, placeholder)
                .id(key.clone())
                .width(width)
                .opened(opened)
                .hover_index(if opened { self.picklist_hover } else { None })
                .hovered(self.hovered_widget.as_ref() == Some(&key)),
        ))
    }

    /// Current scroll offset for a scroll-area key.
    fn scroll_offset(&self, key: &WidgetKey) -> f32 {
        match key {
            WidgetKey::ParentsScroll => self.parents_scroll,
            WidgetKey::ProjectsScroll => self.projects_scroll,
            WidgetKey::LogScroll => self.log_scroll,
            WidgetKey::SettingsScroll => self.settings_scroll,
            _ => 0.0,
        }
    }

    /// Builds the whole widget tree for the current state. Interactive
    /// widgets get stable keys and their transient visual state injected
    /// from `AppState`; scroll viewports share the window height left
    /// over after the fixed rows (header/nav/footer/toolbars) are
    /// measured.
    fn build_ui(&self) -> WidgetNode {
        use crate::ui::widget::WidgetKey as Key;

        let inner_w = (self.window_size.width - 32.0).max(0.0);
        let measure_h = |node: &WidgetNode| node_size(node, &self.fonts, inner_w, 0.0).height;

        let mut root = crate::ui::layout::Column::new()
            .spacing(10.0)
            .padding(16.0)
            .fill_width();

        // Header: title, flexible status text, Stop while running.
        let mut header = crate::ui::layout::Row::new().spacing(12.0).align_center();
        header = header.push(WidgetNode::Leaf(Box::new(
            Text::new("SVN Update Assistant").size(22.0),
        )));
        header = header.push(WidgetNode::Leaf(Box::new(
            Text::new(self.status_message.clone())
                .color(color::text_muted())
                .size(13.0)
                .fill_width(),
        )));
        if self.is_running {
            header = header.push(self.ui_button(Key::Stop, "Stop", ButtonKind::Danger, true));
        }
        let header_node = WidgetNode::Row(header);
        let header_h = measure_h(&header_node);
        root = root.push(header_node);

        // Navigation tabs (active page uses the primary style).
        let mut nav = crate::ui::layout::Row::new().spacing(8.0);
        nav = nav.push(self.ui_button(
            Key::ProjectsTab,
            "Projects",
            if self.page == Page::Projects {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            true,
        ));
        nav = nav.push(self.ui_button(
            Key::SettingsTab,
            "Settings",
            if self.page == Page::Settings {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            },
            true,
        ));
        let nav_node = WidgetNode::Row(nav);
        let nav_h = measure_h(&nav_node);
        root = root.push(nav_node);

        // Credit footer (persistent on both pages).
        let footer_node = WidgetNode::Column(
            crate::ui::layout::Column::new()
                .align_center()
                .spacing(2.0)
                .push(WidgetNode::Leaf(Box::new(
                    Text::new("Developed by Ardi Putra · Code generated by AI")
                        .size(12.0)
                        .color(color::text_muted()),
                )))
                .push(WidgetNode::Leaf(Box::new(
                    Text::new("Licensed under GNU GPL v3.0")
                        .size(12.0)
                        .color(color::text_muted()),
                )))
                .push(WidgetNode::Leaf(Box::new(
                    Text::new("github.com/ardiputracode/svn-update-assistant")
                        .size(12.0)
                        .color(color::text_muted()),
                ))),
        );
        let footer_h = measure_h(&footer_node);

        match self.page {
            Page::Projects => {
                let actions_enabled = !self.is_running;

                // Toolbar (always visible; inert while running).
                let mut toolbar = crate::ui::layout::Row::new().spacing(8.0);
                toolbar = toolbar.push(self.ui_button(
                    Key::AddParentFolder,
                    "Add Parent Folder",
                    ButtonKind::Secondary,
                    actions_enabled,
                ));
                toolbar = toolbar.push(self.ui_button(
                    Key::AddStandaloneFolder,
                    "Add Folder",
                    ButtonKind::Secondary,
                    actions_enabled,
                ));
                toolbar = toolbar.push(self.ui_button(
                    Key::Rescan,
                    "Rescan",
                    ButtonKind::Secondary,
                    actions_enabled,
                ));
                toolbar = toolbar.push(self.ui_button(
                    Key::UpdateAll,
                    "Update All",
                    ButtonKind::Primary,
                    actions_enabled,
                ));
                toolbar = toolbar.push(self.ui_button(
                    Key::UpdateSelected,
                    "Update Selected",
                    ButtonKind::Secondary,
                    actions_enabled,
                ));
                let toolbar_node = WidgetNode::Row(toolbar);
                let toolbar_h = measure_h(&toolbar_node);

                // Configured folders (scrolls when the list is long).
                let mut parents = crate::ui::layout::Column::new().spacing(4.0);
                if self.config.parent_folders.is_empty()
                    && self.config.standalone_folders.is_empty()
                {
                    parents = parents.push(WidgetNode::Leaf(Box::new(
                        Text::new(
                            "No folders yet. Use \"Add Parent Folder\" for a folder containing working copies, or \"Add Folder\" for a single working copy.",
                        )
                        .size(14.0)
                        .fill_width(),
                    )));
                } else {
                    for parent in &self.config.parent_folders {
                        let mut parent_row = crate::ui::layout::Row::new().spacing(8.0);
                        parent_row = parent_row.push(WidgetNode::Leaf(Box::new(
                            Text::new(parent.display().to_string()).size(14.0).fill_width(),
                        )));
                        parent_row = parent_row.push(self.ui_button(
                            Key::RemoveParentFolder(parent.clone()),
                            "Remove",
                            ButtonKind::Secondary,
                            actions_enabled,
                        ));
                        parents = parents.push(WidgetNode::Row(parent_row));
                    }
                    for folder in &self.config.standalone_folders {
                        let mut folder_row = crate::ui::layout::Row::new().spacing(8.0);
                        folder_row = folder_row.push(WidgetNode::Leaf(Box::new(
                            Text::new(format!("{} (single folder)", folder.display()))
                                .size(14.0)
                                .fill_width(),
                        )));
                        folder_row = folder_row.push(self.ui_button(
                            Key::RemoveStandaloneFolder(folder.clone()),
                            "Remove",
                            ButtonKind::Secondary,
                            actions_enabled,
                        ));
                        parents = parents.push(WidgetNode::Row(folder_row));
                    }
                }
                for error in &self.scan_errors {
                    parents = parents.push(WidgetNode::Leaf(Box::new(
                        Text::new(format!("⚠ {error}")).color(color::error()).size(13.0).fill_width(),
                    )));
                }
                let parents_content = WidgetNode::Column(parents);
                let parents_content_h = measure_h(&parents_content);
                let (parents_node, parents_h) = if parents_content_h > 110.0 {
                    (
                        WidgetNode::ScrollArea(Box::new(
                            crate::ui::layout::ScrollArea::new(parents_content, 110.0)
                                .key(Key::ParentsScroll)
                                .scroll_offset(self.scroll_offset(&Key::ParentsScroll)),
                        )),
                        110.0,
                    )
                } else {
                    (parents_content, parents_content_h)
                };

                // Search + status filter row.
                let visible = self.visible_projects();
                let filter_options: Vec<String> =
                    StatusFilter::all().iter().map(|f| f.label().to_string()).collect();
                let filter_selected = StatusFilter::all()
                    .iter()
                    .position(|f| *f == self.status_filter)
                    .unwrap_or(0);
                let mut search_row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                search_row = search_row.push(self.ui_text_input(
                    Key::SearchInput,
                    "Search projects by name or path...",
                    &self.search,
                ));
                search_row = search_row.push(self.ui_picklist(
                    Key::StatusFilter,
                    filter_options,
                    filter_selected,
                    "Filter",
                    190.0,
                ));
                search_row = search_row.push(WidgetNode::Leaf(Box::new(
                    Text::new(format!(
                        "{} of {} project(s) shown",
                        visible.len(),
                        self.projects.len()
                    ))
                    .size(13.0)
                    .color(color::text_muted()),
                )));
                let search_node = WidgetNode::Row(search_row);
                let search_h = measure_h(&search_node);

                // Project rows.
                let mut projects_list = crate::ui::layout::Column::new().spacing(6.0);
                if self.projects.is_empty()
                    && self.config.parent_folders.is_empty()
                    && self.config.standalone_folders.is_empty()
                {
                    projects_list = projects_list.push(WidgetNode::Leaf(Box::new(
                        Text::new(
                            "No folders yet. Add a parent folder or a single folder to see working copies here.",
                        )
                        .size(15.0)
                        .fill_width(),
                    )));
                } else if self.projects.is_empty() && self.scan_errors.is_empty() {
                    projects_list = projects_list.push(WidgetNode::Leaf(Box::new(
                        Text::new("No SVN working copies found in the configured folders.")
                            .size(15.0)
                            .fill_width(),
                    )));
                } else if visible.is_empty() {
                    projects_list = projects_list.push(WidgetNode::Leaf(Box::new(
                        Text::new("No projects match the current search/filter.")
                            .size(15.0)
                            .fill_width(),
                    )));
                } else {
                    for project in &visible {
                        let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                        row = row.push(self.ui_checkbox(
                            Key::ProjectEnabled(project.path.clone()),
                            project.display_name(),
                            project.enabled,
                            actions_enabled,
                        ));
                        row = row.push(WidgetNode::Leaf(Box::new(
                            Text::new(project.path.display().to_string())
                                .size(13.0)
                                .color(color::text_muted())
                                .fill_width(),
                        )));
                        row = row.push(WidgetNode::Leaf(Box::new(
                            Text::new(project.status.display()).size(13.0),
                        )));
                        row = row.push(WidgetNode::Leaf(Box::new(
                            Text::new(
                                project.last_run.clone().unwrap_or_else(|| "-".to_string()),
                            )
                            .size(13.0)
                            .width(118.0),
                        )));
                        row = row.push(WidgetNode::Leaf(Box::new(
                            Text::new(format_duration(project.duration_ms))
                                .size(13.0)
                                .width(52.0),
                        )));
                        row = row.push(self.ui_button(
                            Key::ProjectUpdate(project.path.clone()),
                            "Update",
                            ButtonKind::Secondary,
                            actions_enabled,
                        ));
                        projects_list = projects_list.push(WidgetNode::Row(row));
                    }
                }
                let projects_content = WidgetNode::Column(projects_list);

                // Log header row + lines.
                let mut log_header = crate::ui::layout::Row::new().spacing(10.0).align_center();
                log_header = log_header.push(WidgetNode::Leaf(Box::new(
                    Text::new("Log").size(15.0),
                )));
                log_header = log_header.push(self.ui_checkbox(
                    Key::StickToBottom,
                    "Stick to bottom",
                    self.stick_to_bottom,
                    true,
                ));
                log_header = log_header.push(self.ui_button(
                    Key::CopyLog,
                    "Copy",
                    ButtonKind::Secondary,
                    true,
                ));
                log_header = log_header.push(self.ui_button(
                    Key::ExportLog,
                    "Export",
                    ButtonKind::Secondary,
                    true,
                ));
                log_header = log_header.push(self.ui_button(
                    Key::ClearLog,
                    "Clear",
                    ButtonKind::Secondary,
                    true,
                ));
                let log_header_node = WidgetNode::Row(log_header);
                let log_header_h = measure_h(&log_header_node);

                let mut log_lines = crate::ui::layout::Column::new().spacing(2.0);
                if self.log_store.is_empty() {
                    log_lines = log_lines.push(WidgetNode::Leaf(Box::new(
                        Text::new("(no log lines yet)").size(13.0),
                    )));
                } else {
                    for line in self.log_store.lines() {
                        log_lines = log_lines.push(WidgetNode::Leaf(Box::new(
                            Text::new(line.to_string()).size(13.0),
                        )));
                    }
                }
                let log_content = WidgetNode::Column(log_lines);
                let log_content_h = measure_h(&log_content);

                // Share the leftover window height between the project
                // list and the log panel (root: 8 children, 7 gaps).
                let fixed_h = header_h
                    + nav_h
                    + toolbar_h
                    + parents_h
                    + search_h
                    + log_header_h
                    + footer_h
                    + 10.0 * 7.0
                    + 32.0;
                let remaining = (self.window_size.height - fixed_h).max(0.0);
                let (projects_h, log_h) = if remaining >= 240.0 {
                    (
                        (remaining * 0.6).clamp(120.0, 460.0),
                        (remaining * 0.4).clamp(90.0, 300.0),
                    )
                } else {
                    (120.0, 90.0)
                };
                let projects_content_h = measure_h(&projects_content);
                let projects_offset = self
                    .projects_scroll
                    .min((projects_content_h - projects_h).max(0.0));
                let log_offset = if self.stick_to_bottom {
                    (log_content_h - log_h).max(0.0)
                } else {
                    self.log_scroll.min((log_content_h - log_h).max(0.0))
                };

                root = root.push(toolbar_node);
                root = root.push(parents_node);
                root = root.push(search_node);
                root = root.push(WidgetNode::ScrollArea(Box::new(
                    crate::ui::layout::ScrollArea::new(projects_content, projects_h)
                        .key(Key::ProjectsScroll)
                        .scroll_offset(projects_offset),
                )));
                root = root.push(log_header_node);
                root = root.push(WidgetNode::ScrollArea(Box::new(
                    crate::ui::layout::ScrollArea::new(log_content, log_h)
                        .key(Key::LogScroll)
                        .scroll_offset(log_offset),
                )));
            }
            Page::Settings => {
                fn heading(label: &str) -> WidgetNode {
                    WidgetNode::Leaf(Box::new(Text::new(label.to_string()).size(16.0)))
                }
                fn label(text: &str) -> WidgetNode {
                    WidgetNode::Leaf(Box::new(Text::new(text.to_string()).width(190.0)))
                }
                fn hint(text: &str) -> WidgetNode {
                    WidgetNode::Leaf(Box::new(
                        Text::new(text.to_string())
                            .size(13.0)
                            .color(color::text_muted())
                            .fill_width(),
                    ))
                }

                let tortoise_found = self.config.tortoise_proc_path.is_file();
                let mode_options: Vec<String> = NotificationMode::all()
                    .iter()
                    .map(|m| m.label().to_string())
                    .collect();
                let mode_selected = NotificationMode::all()
                    .iter()
                    .position(|m| *m == self.config.notification_mode)
                    .unwrap_or(0);
                let platform_options: Vec<String> = WebhookPlatform::all()
                    .iter()
                    .map(|p| p.label().to_string())
                    .collect();
                let platform_selected = WebhookPlatform::all()
                    .iter()
                    .position(|p| *p == self.config.webhook.platform)
                    .unwrap_or(0);
                let webhook_hint = match self.config.webhook.platform {
                    WebhookPlatform::Generic => "Posts the JSON payload to any HTTP endpoint.",
                    WebhookPlatform::Discord => {
                        "Sends one formatted embed per event to a Discord webhook URL."
                    }
                };

                let mut settings = crate::ui::layout::Column::new().spacing(10.0);
                settings = settings.push(heading("Settings"));
                // TortoiseProc path
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(label("TortoiseProc.exe path:"));
                    row = row.push(self.ui_text_input(
                        Key::TortoisePathInput,
                        "C:\\Program Files\\TortoiseSVN\\bin\\TortoiseProc.exe",
                        &self.tortoise_path_text,
                    ));
                    row = row.push(self.ui_button(
                        Key::BrowseTortoisePath,
                        "Browse",
                        ButtonKind::Secondary,
                        true,
                    ));
                    row = row.push(WidgetNode::Leaf(Box::new(
                        if tortoise_found {
                            Text::new("✓ Found").size(13.0).color(color::success())
                        } else {
                            Text::new("✗ Not found").size(13.0).color(color::error())
                        },
                    )));
                    settings = settings.push(WidgetNode::Row(row));
                }
                // Notifications
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(label("Notifications:"));
                    row = row.push(self.ui_picklist(
                        Key::NotificationMode,
                        mode_options,
                        mode_selected,
                        "Notification mode",
                        220.0,
                    ));
                    row = row.push(hint("Controls the toast for finished projects and runs."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                // Webhook platform
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(label("Webhook platform:"));
                    row = row.push(self.ui_picklist(
                        Key::WebhookPlatform,
                        platform_options,
                        platform_selected,
                        "Webhook platform",
                        220.0,
                    ));
                    row = row.push(hint(webhook_hint));
                    settings = settings.push(WidgetNode::Row(row));
                }
                // Webhook enabled + URL + Test
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::WebhookEnabled,
                        "Webhook enabled",
                        self.config.webhook.enabled,
                        true,
                    ));
                    row = row.push(WidgetNode::Leaf(Box::new(
                        Text::new("URL:").width(40.0),
                    )));
                    row = row.push(self.ui_text_input(
                        Key::WebhookUrlInput,
                        self.config.webhook.platform.url_placeholder(),
                        &self.webhook_url_text,
                    ));
                    row = row.push(self.ui_button(
                        Key::TestWebhook,
                        "Test",
                        ButtonKind::Secondary,
                        true,
                    ));
                    settings = settings.push(WidgetNode::Row(row));
                }
                // Webhook events
                {
                    let mut row = crate::ui::layout::Row::new().spacing(16.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::WebhookProjectEvents,
                        "Send on project finished",
                        self.webhook_project_events,
                        true,
                    ));
                    row = row.push(self.ui_checkbox(
                        Key::WebhookRunEvents,
                        "Send on run finished",
                        self.webhook_run_events,
                        true,
                    ));
                    settings = settings.push(WidgetNode::Row(row));
                }
                // Log retention
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(label("Log retention (days):"));
                    row = row.push(self.ui_text_input_width(
                        Key::RetentionInput,
                        "30",
                        &self.retention_text,
                        90.0,
                    ));
                    row = row.push(hint("Older daily log files are deleted automatically."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                settings = settings.push(heading("Startup and tray"));
                {
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::AutoStart,
                        "Start with Windows",
                        self.config.auto_start,
                        true,
                    ));
                    row = row.push(hint("Adds the app to Task Manager > Startup apps."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                {
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::StartMinimized,
                        "Start minimized",
                        self.config.start_minimized,
                        true,
                    ));
                    row = row.push(hint("Opens hidden in the system tray."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                {
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::MinimizeToTray,
                        "Minimize to tray on close",
                        self.config.minimize_to_tray_on_close,
                        true,
                    ));
                    row = row.push(hint("Closing the window keeps the app available in the tray."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                {
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::AutoUpdateOnStartup,
                        "Auto-update on startup",
                        self.config.auto_update_on_startup,
                        true,
                    ));
                    row = row.push(hint(
                        "Runs enabled projects 60 seconds after a Windows startup launch.",
                    ));
                    settings = settings.push(WidgetNode::Row(row));
                }
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(label("System tray:"));
                    row = row.push(WidgetNode::Leaf(Box::new(
                        if self.tray.is_some() {
                            Text::new("Active").fill_width()
                        } else {
                            Text::new("Unavailable; closing the window exits the app.")
                                .color(color::error())
                                .fill_width()
                        },
                    )));
                    settings = settings.push(WidgetNode::Row(row));
                }
                settings = settings.push(heading("Updates"));
                {
                    let mut row = crate::ui::layout::Row::new().spacing(8.0).align_center();
                    row = row.push(label(&format!(
                        "Current version: v{}",
                        env!("CARGO_PKG_VERSION")
                    )));
                    row = row.push(hint("Checks GitHub Releases for a newer app version."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                {
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_checkbox(
                        Key::AutoCheckUpdates,
                        "Automatically check for app updates",
                        self.config.auto_check_updates,
                        true,
                    ));
                    row = row.push(hint("10 seconds after start; installing always needs your click."));
                    settings = settings.push(WidgetNode::Row(row));
                }
                {
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_button(
                        Key::CheckUpdatesNow,
                        "Check now",
                        ButtonKind::Secondary,
                        !self.app_update_busy,
                    ));
                    row = row.push(WidgetNode::Leaf(Box::new(
                        Text::new(self.app_update_status.clone())
                            .size(13.0)
                            .color(color::text_muted())
                            .fill_width(),
                    )));
                    settings = settings.push(WidgetNode::Row(row));
                }
                if self.available_app_update.is_some() {
                    let install_enabled = !app_update_install_blocked(
                        self.is_running,
                        self.pending_quit,
                        self.app_update_busy,
                        self.available_app_update.is_some(),
                    );
                    let mut row = crate::ui::layout::Row::new().spacing(12.0).align_center();
                    row = row.push(self.ui_button(
                        Key::InstallUpdate,
                        "Install update",
                        ButtonKind::Primary,
                        install_enabled,
                    ));
                    if let Some(info) = &self.available_app_update {
                        row = row.push(WidgetNode::Leaf(Box::new(
                            Text::new(format!("Version {} is available.", info.version))
                                .size(13.0)
                                .color(color::success())
                                .fill_width(),
                        )));
                    }
                    settings = settings.push(WidgetNode::Row(row));
                }

                let settings_content = WidgetNode::Column(settings);
                // Root here has 4 children (header, nav, scroll, footer).
                let fixed_h = header_h + nav_h + footer_h + 10.0 * 3.0 + 32.0;
                let scroll_h = (self.window_size.height - fixed_h).max(120.0);
                root = root.push(WidgetNode::ScrollArea(Box::new(
                    crate::ui::layout::ScrollArea::new(settings_content, scroll_h)
                        .key(Key::SettingsScroll)
                        .scroll_offset(self.scroll_offset(&Key::SettingsScroll)),
                )));
            }
        }

        root = root.push(footer_node);
        WidgetNode::Column(root)
    }
}

/// ApplicationHandler for winit's run_app() API. Owns the window, the
/// softbuffer surface and the tiny-skia pixmap; input events are
/// translated to logical coordinates, dispatched into a freshly built
/// widget tree, and the resulting `WidgetEvent`s are applied to
/// `AppState`. Background results (worker, side effects, app updates,
/// tray) are polled from `about_to_wait`; the loop sleeps with
/// `ControlFlow::WaitUntil` at the next timer/poll deadline instead of
/// repainting continuously.
struct AppHandler {
    surface: Option<softbuffer::Surface<raw_window_handle::DisplayHandle<'static>, Window>>,
    pixmap: Option<tiny_skia::Pixmap>,
    app_state: Option<AppState>,
    mouse_pos: Point,
    scale_factor: f64,
    config: AppConfig,
    load_error: Option<String>,
    launch: LaunchOptions,
    window_icon: Option<winit::window::Icon>,
    worker_cmd_tx: mpsc::UnboundedSender<worker::WorkerCommand>,
    worker_event_tx: mpsc::Sender<WorkerEvent>,
    worker_event_rx: Option<mpsc::Receiver<WorkerEvent>>,
    app_update_cmd_tx: mpsc::UnboundedSender<AppUpdateCommand>,
    side_effect_cmd_tx: mpsc::UnboundedSender<SideEffectCommand>,
    side_effect_result_rx: Option<mpsc::Receiver<Result<String, String>>>,
    app_update_result_rx: Option<mpsc::Receiver<AppUpdateResult>>,
    auto_update_deadline: Option<Instant>,
    app_update_deadline: Option<Instant>,
    fonts: Fonts,
}

impl AppHandler {
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: AppConfig,
        load_error: Option<String>,
        window_icon: Option<winit::window::Icon>,
        worker_cmd_tx: mpsc::UnboundedSender<worker::WorkerCommand>,
        worker_event_tx: mpsc::Sender<WorkerEvent>,
        worker_event_rx: mpsc::Receiver<WorkerEvent>,
        app_update_cmd_tx: mpsc::UnboundedSender<AppUpdateCommand>,
        side_effect_cmd_tx: mpsc::UnboundedSender<SideEffectCommand>,
        side_effect_result_rx: mpsc::Receiver<Result<String, String>>,
        app_update_result_rx: mpsc::Receiver<AppUpdateResult>,
        fonts: Fonts,
    ) -> Self {
        Self {
            surface: None,
            pixmap: None,
            app_state: None,
            mouse_pos: Point::new(0.0, 0.0),
            scale_factor: 1.0,
            config,
            load_error,
            launch: LaunchOptions::default(),
            window_icon,
            worker_cmd_tx,
            worker_event_tx,
            worker_event_rx: Some(worker_event_rx),
            app_update_cmd_tx,
            side_effect_cmd_tx,
            side_effect_result_rx: Some(side_effect_result_rx),
            app_update_result_rx: Some(app_update_result_rx),
            auto_update_deadline: None,
            app_update_deadline: None,
            fonts,
        }
    }

    /// Converts a physical cursor position to logical coordinates.
    fn logical_mouse(&self, position: winit::dpi::PhysicalPosition<f64>) -> Point {
        let scale = self.scale_factor.max(0.01);
        Point::new((position.x / scale) as f32, (position.y / scale) as f32)
    }

    /// Applies window-visibility and quit requests queued by `AppState`
    /// (hide/show to tray, exit after a quit-while-running stop).
    fn after_ui_change(&mut self, event_loop: &ActiveEventLoop) {
        let Some(app) = self.app_state.as_mut() else {
            return;
        };
        if let Some(visible) = app.window_visible_request.take() {
            if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                window.set_visible(visible);
                if visible {
                    let _ = window.focus_window();
                }
            }
        }
        if app.quit_requested {
            event_loop.exit();
        }
    }

    /// Polls every background channel (worker events, side-effect
    /// results, app-update results, tray actions) without blocking.
    /// Returns true when any message was processed.
    fn poll_channels(&mut self) -> bool {
        let Some(app) = self.app_state.as_mut() else {
            return false;
        };
        let mut dirty = false;
        while let Ok(event) = app.worker_event_rx.try_recv() {
            app.handle_message(AppMessage::WorkerProgress(event));
            dirty = true;
        }
        while let Ok(result) = app.side_effect_result_rx.try_recv() {
            app.handle_message(AppMessage::SideEffectDone(result));
            dirty = true;
        }
        while let Ok(result) = app.app_update_result_rx.try_recv() {
            match result {
                AppUpdateResult::Checked(result) => {
                    app.handle_message(AppMessage::AppUpdateChecked(result))
                }
                AppUpdateResult::Downloaded(result) => {
                    app.handle_message(AppMessage::AppUpdateDownloaded(result))
                }
            }
            dirty = true;
        }
        let mut tray_actions = Vec::new();
        if let Some(rx) = app.tray_event_rx.as_mut() {
            while let Ok(action) = rx.try_recv() {
                tray_actions.push(action);
            }
        }
        for action in tray_actions {
            app.handle_message(AppMessage::TrayAction(action));
            dirty = true;
        }
        dirty
    }

    /// Dispatches a pointer/wheel event into a freshly built tree and
    /// applies the result, maintaining press/focus/picklist bookkeeping
    /// that the widgets themselves cannot persist across rebuilds.
    fn dispatch_pointer(&mut self, event: Event) -> bool {
        let Some(app) = self.app_state.as_mut() else {
            return false;
        };
        let mouse = self.mouse_pos;
        let mut root = app.build_ui();
        let (boxes, _) = layout_tree(&root, &app.fonts, app.window_size);
        let mut index = 0;
        let result = dispatch_event(&mut root, &boxes, &event, mouse, &mut index, 0.0);

        match &event {
            Event::MouseMoved(_) => {
                if result == WidgetEvent::None {
                    let had_hover = app.hovered_widget.take().is_some();
                    app.picklist_hover = None;
                    had_hover
                } else {
                    app.apply_widget_event(result)
                }
            }
            Event::MousePressed(_) => {
                let is_focus = matches!(result, WidgetEvent::TextInputFocused(..));
                let is_press = matches!(
                    result,
                    WidgetEvent::WidgetPressed(..)
                        | WidgetEvent::TextInputFocused(..)
                        | WidgetEvent::PickListToggled(..)
                        | WidgetEvent::HoverChanged(..)
                );
                let changed = app.apply_widget_event(result.clone());
                if !is_focus {
                    app.focused_widget = None;
                }
                if !is_press {
                    app.pressed_widget = None;
                    // A press outside the open pick list (and outside its
                    // options, which report HoverChanged) closes it.
                    if !matches!(result, WidgetEvent::HoverChanged(..)) {
                        app.opened_picklist = None;
                        app.picklist_hover = None;
                    }
                }
                changed || !is_focus || !is_press
            }
            Event::MouseReleased(_) => {
                let changed = app.apply_widget_event(result);
                app.pressed_widget = None;
                changed
            }
            Event::MouseWheel(_) => app.apply_widget_event(result),
            _ => false,
        }
    }

    /// Dispatches a keyboard event to the focused text input, if any.
    fn dispatch_keyboard_event(&mut self, event: Event) -> bool {
        let Some(app) = self.app_state.as_mut() else {
            return false;
        };
        if matches!(event, Event::KeyDown(UiKey::Escape)) && app.focused_widget.is_some() {
            app.focused_widget = None;
            return true;
        }
        let Some(focused) = app.focused_widget.clone() else {
            return false;
        };
        let mut root = app.build_ui();
        let (boxes, _) = layout_tree(&root, &app.fonts, app.window_size);
        let mut index = 0;
        let result = dispatch_keyboard(&mut root, &boxes, &event, &focused, &mut index);
        app.apply_widget_event(result)
    }

    /// Resizes pixmap/surface and logical window size for a new physical
    /// inner size at the current DPI scale factor.
    fn apply_resize(&mut self, physical: winit::dpi::PhysicalSize<u32>) {
        let (w, h) = (physical.width.max(1), physical.height.max(1));
        if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
            self.scale_factor = window.scale_factor();
        }
        let scale = self.scale_factor.max(0.01);
        if let Some(app) = self.app_state.as_mut() {
            app.window_size = crate::ui::widget::Size::new(w as f32 / scale as f32, h as f32 / scale as f32);
        }
        self.pixmap = tiny_skia::Pixmap::new(w, h);
        if let Some(surface) = self.surface.as_mut() {
            let _ = surface.resize(
                std::num::NonZeroU32::new(w).unwrap_or(std::num::NonZeroU32::MIN),
                std::num::NonZeroU32::new(h).unwrap_or(std::num::NonZeroU32::MIN),
            );
        }
        if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
            window.request_redraw();
        }
    }
}

impl ApplicationHandler<()> for AppHandler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.surface.is_some() {
            return;
        }

        let autostart_launch = std::env::args().any(|arg| arg == "--minimized");
        let start_hidden = autostart_launch || self.config.start_minimized;
        self.launch = LaunchOptions {
            autostart_launch,
            start_hidden,
        };

        let win = event_loop
            .create_window(
                WindowAttributes::default()
                    .with_title("SVN Update Assistant")
                    .with_inner_size(winit::dpi::LogicalSize::new(
                        WINDOW_WIDTH as f64,
                        WINDOW_HEIGHT as f64,
                    ))
                    .with_visible(!start_hidden)
                    .with_window_icon(self.window_icon.clone()),
            )
            .unwrap();
        self.scale_factor = win.scale_factor();
        let physical = win.inner_size();

        let display_handle = event_loop.display_handle().unwrap();
        let display_handle: DisplayHandle<'static> =
            unsafe { std::mem::transmute(display_handle) };
        let context = softbuffer::Context::new(display_handle).unwrap();
        let sf = softbuffer::Surface::new(&context, win).unwrap();

        self.surface = Some(sf);
        self.pixmap = tiny_skia::Pixmap::new(physical.width.max(1), physical.height.max(1));
        let _ = self.surface.as_mut().unwrap().resize(
            std::num::NonZeroU32::new(physical.width.max(1)).unwrap(),
            std::num::NonZeroU32::new(physical.height.max(1)).unwrap(),
        );

        let mut app_state = AppState::new(
            self.config.clone(),
            AppConfig::default_path(),
            log::LogStore::default_data_dir(),
            self.launch,
            self.load_error.take(),
            self.worker_cmd_tx.clone(),
            self.worker_event_tx.clone(),
            self.worker_event_rx.take().unwrap(),
            self.app_update_cmd_tx.clone(),
            self.side_effect_cmd_tx.clone(),
            self.side_effect_result_rx.take().unwrap(),
            self.app_update_result_rx.take().unwrap(),
            self.fonts.clone(),
        );
        app_state.fonts.set_scale(self.scale_factor as f32);
        if start_hidden && app_state.tray.is_none() {
            // Hidden without a tray would be unreachable; show instead.
            app_state.add_log(
                "Started hidden but the system tray is unavailable; showing the window.",
            );
            if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                window.set_visible(true);
            }
        }
        self.app_state = Some(app_state);

        let now = Instant::now();
        if let Some(app) = self.app_state.as_ref() {
            if self.launch.autostart_launch && app.config.auto_update_on_startup {
                self.auto_update_deadline = Some(now + AUTO_UPDATE_DELAY);
            }
            if app.config.auto_check_updates {
                self.app_update_deadline = Some(now + APP_UPDATE_CHECK_DELAY);
            }
        }

        self.surface.as_ref().unwrap().window().request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(app) = self.app_state.as_mut() {
                    app.handle_message(AppMessage::WindowCloseRequested);
                }
                self.after_ui_change(event_loop);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_pos = self.logical_mouse(position);
                let dirty = self.dispatch_pointer(Event::MouseMoved(self.mouse_pos));
                self.after_ui_change(event_loop);
                if dirty {
                    if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    let evt = match state {
                        ElementState::Pressed => Event::MousePressed(self.mouse_pos),
                        ElementState::Released => Event::MouseReleased(self.mouse_pos),
                    };
                    let dirty = self.dispatch_pointer(evt);
                    self.after_ui_change(event_loop);
                    if dirty {
                        if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                            window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if dy != 0.0 {
                    let dirty = self.dispatch_pointer(Event::MouseWheel(dy));
                    self.after_ui_change(event_loop);
                    if dirty {
                        if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                            window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event: key_event, .. } => {
                if key_event.state == ElementState::Pressed && !key_event.repeat {
                    let mut dirty = false;
                    match &key_event.logical_key {
                        WinitKey::Named(named) => {
                            let key = match named {
                                NamedKey::Backspace => Some(UiKey::Backspace),
                                NamedKey::Delete => Some(UiKey::Delete),
                                NamedKey::Enter => Some(UiKey::Enter),
                                NamedKey::Escape => Some(UiKey::Escape),
                                NamedKey::Tab => Some(UiKey::Tab),
                                NamedKey::ArrowLeft => Some(UiKey::Left),
                                NamedKey::ArrowRight => Some(UiKey::Right),
                                NamedKey::Home => Some(UiKey::Home),
                                NamedKey::End => Some(UiKey::End),
                                _ => None,
                            };
                            if let Some(key) = key {
                                dirty = self.dispatch_keyboard_event(Event::KeyDown(key)) || dirty;
                            }
                        }
                        WinitKey::Character(_) => {
                            if let Some(text) = key_event.text.as_ref() {
                                for c in text.chars() {
                                    if !c.is_control() {
                                        dirty =
                                            self.dispatch_keyboard_event(Event::Char(c)) || dirty;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    self.after_ui_change(event_loop);
                    if dirty {
                        if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                            window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::Resized(physical) => {
                self.apply_resize(physical);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                    self.scale_factor = window.scale_factor();
                    let physical = window.inner_size();
                    self.apply_resize(physical);
                }
            }
            WindowEvent::RedrawRequested => {
                let _ = self.poll_channels();
                self.after_ui_change(event_loop);
                if let (Some(app_state), Some(pixmap), Some(surface)) =
                    (self.app_state.as_mut(), self.pixmap.as_mut(), self.surface.as_mut())
                {
                    app_state.fonts.set_scale(self.scale_factor as f32);
                    let root = app_state.build_ui();
                    let (boxes, _) = layout_tree(&root, &app_state.fonts, app_state.window_size);

                    pixmap.fill(color::bg());

                    let mut index = 0;
                    paint_tree(&root, &app_state.fonts, &boxes, pixmap, &mut index, 0.0);

                    if let Ok(mut buffer) = surface.buffer_mut() {
                        let buf = buffer.as_mut();
                        let data = pixmap.data();
                        if buf.len() * 4 == data.len() {
                            for (i, pixel) in buf.iter_mut().enumerate() {
                                let base = i * 4;
                                let r = data[base];
                                let g = data[base + 1];
                                let b = data[base + 2];
                                *pixel = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
                            }
                            buffer.present().ok();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let auto_due = matches!(self.auto_update_deadline, Some(due) if now >= due);
        let check_due = matches!(self.app_update_deadline, Some(due) if now >= due);
        if auto_due {
            self.auto_update_deadline = None;
        }
        if check_due {
            self.app_update_deadline = None;
        }

        let mut dirty = false;
        if let Some(app) = self.app_state.as_mut() {
            if auto_due {
                app.handle_message(AppMessage::AutoUpdateDue);
                dirty = true;
            }
            if check_due {
                app.handle_message(AppMessage::AppUpdateCheckDue);
                dirty = true;
            }
        }
        dirty = self.poll_channels() || dirty;
        self.after_ui_change(event_loop);
        if dirty {
            if let Some(window) = self.surface.as_ref().map(|s| s.window()) {
                window.request_redraw();
            }
        }

        // Sleep until the next timer, or wake periodically while a run
        // is active / the tray exists so channel polling stays timely.
        let mut deadline: Option<Instant> = None;
        for candidate in [self.auto_update_deadline, self.app_update_deadline] {
            if let Some(due) = candidate {
                deadline = Some(match deadline {
                    Some(current) => current.min(due),
                    None => due,
                });
            }
        }
        let periodic = self
            .app_state
            .as_ref()
            .is_some_and(|app| app.is_running || app.tray.is_some());
        if periodic {
            let poll_at = Instant::now() + Duration::from_millis(50);
            deadline = Some(match deadline {
                Some(current) => current.min(poll_at),
                None => poll_at,
            });
        }
        match deadline {
            Some(due) => event_loop.set_control_flow(ControlFlow::WaitUntil(due)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// Runs toast/webhook side effects on a dedicated background thread with
/// its own tokio runtime; each result is reported back to the UI thread
/// as `SideEffectDone`. Failures are strings, never panics.
fn spawn_side_effect_thread(
    mut cmd_rx: mpsc::UnboundedReceiver<SideEffectCommand>,
    result_tx: mpsc::Sender<Result<String, String>>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async move {
            while let Some(cmd) = cmd_rx.recv().await {
                let result = match cmd {
                    SideEffectCommand::NotifyProject {
                        mode,
                        name,
                        status,
                        duration_ms,
                        settings,
                        payload,
                    } => {
                        let mut errors = Vec::new();
                        if let Err(err) = notify::notify_project(mode, &name, status, duration_ms)
                        {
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
                    }
                    SideEffectCommand::NotifySummary {
                        mode,
                        summary,
                        settings,
                        payload,
                    } => {
                        let mut errors = Vec::new();
                        if let Err(err) = notify::notify_summary(
                            mode,
                            summary.succeeded,
                            summary.failed,
                            summary.cancelled,
                            summary.skipped,
                        ) {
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
                    }
                    SideEffectCommand::Toast {
                        title,
                        body,
                        success_message,
                    } => notify::send_toast(&title, &body).map(|_| success_message),
                    SideEffectCommand::TestWebhook { settings, payload } => {
                        webhook::send(&settings, &payload)
                            .await
                            .map(|()| "Test webhook delivered".to_string())
                    }
                };
                if result_tx.send(result).await.is_err() {
                    break;
                }
            }
        });
    });
}

fn main() {
    let (config, load_error) = match AppConfig::load() {
        Ok(config) => (config, None),
        Err(err) => (AppConfig::default(), Some(err)),
    };

    let window_icon = icon::decode_ico_rgba(icon::ICON_BYTES)
        .ok()
        .and_then(|(rgba, width, height)| winit::window::Icon::from_rgba(rgba, width, height).ok());

    let fonts = Fonts::new().unwrap_or_else(|err| {
        eprintln!("Font loading warning: {err}");
        panic!("{err}");
    });

    let event_loop = EventLoop::new().unwrap();

    let (worker_cmd_tx, mut worker_cmd_rx) = mpsc::unbounded_channel::<worker::WorkerCommand>();
    let (worker_event_tx, worker_event_rx) = mpsc::channel::<WorkerEvent>(128);
    let (app_update_cmd_tx, mut app_update_cmd_rx) =
        mpsc::unbounded_channel::<AppUpdateCommand>();
    let (app_update_result_tx, app_update_result_rx) =
        mpsc::channel::<AppUpdateResult>(16);
    let (side_effect_cmd_tx, side_effect_cmd_rx) =
        mpsc::unbounded_channel::<SideEffectCommand>();
    let (side_effect_result_tx, side_effect_result_rx) =
        mpsc::channel::<Result<String, String>>(128);

    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async move {
            while let Some(cmd) = worker_cmd_rx.recv().await {
                match cmd {
                    worker::WorkerCommand::StartRun {
                        request,
                        cancel,
                        event_tx,
                    } => {
                        let event_tx = event_tx.clone();
                        tokio::spawn(async move {
                            let _ = runner::run_all(request, cancel, event_tx).await;
                        });
                    }
                }
            }
        });
    });

    let app_update_result_tx_thread = app_update_result_tx.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async move {
            while let Some(cmd) = app_update_cmd_rx.recv().await {
                match cmd {
                    AppUpdateCommand::CheckLatest => {
                        let result = updater::check_latest().await;
                        let _ = app_update_result_tx_thread
                            .send(AppUpdateResult::Checked(result))
                            .await;
                    }
                    AppUpdateCommand::DownloadVerified(info) => {
                        let result = updater::download_verified(&info).await;
                        let _ = app_update_result_tx_thread
                            .send(AppUpdateResult::Downloaded(result))
                            .await;
                    }
                }
            }
        });
    });

    spawn_side_effect_thread(
        side_effect_cmd_rx,
        side_effect_result_tx.clone(),
    );

    let mut handler = AppHandler::new(
        config,
        load_error,
        window_icon,
        worker_cmd_tx,
        worker_event_tx,
        worker_event_rx,
        app_update_cmd_tx,
        side_effect_cmd_tx,
        side_effect_result_rx,
        app_update_result_rx,
        fonts,
    );

    event_loop.run_app(&mut handler).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::layout::{dispatch_event, layout_tree, node_size, ScrollArea};
    use crate::ui::widget::Button;

    /// Builds an `AppState` directly (no tray, registry, or boot side
    /// effects) with channels whose senders are kept alive by the state.
    fn test_app(dir: &Path) -> AppState {
        let config = AppConfig::default();
        let (worker_cmd_tx, _worker_cmd_rx) =
            mpsc::unbounded_channel::<worker::WorkerCommand>();
        let (worker_event_tx, worker_event_rx) = mpsc::channel::<WorkerEvent>(128);
        let (app_update_cmd_tx, _app_update_cmd_rx) =
            mpsc::unbounded_channel::<AppUpdateCommand>();
        let (side_effect_cmd_tx, _side_effect_cmd_rx) =
            mpsc::unbounded_channel::<SideEffectCommand>();
        let (_side_effect_result_tx, side_effect_result_rx) =
            mpsc::channel::<Result<String, String>>(128);
        let (_app_update_result_tx, app_update_result_rx) =
            mpsc::channel::<AppUpdateResult>(16);
        let retention_days = config.log_retention_days;
        AppState {
            tortoise_path_text: config.tortoise_proc_path.display().to_string(),
            webhook_url_text: config.webhook.url.clone(),
            webhook_project_events: false,
            webhook_run_events: false,
            retention_text: retention_days.to_string(),
            config,
            config_path: dir.join("config.json"),
            projects: Vec::new(),
            scan_errors: Vec::new(),
            search: String::new(),
            status_filter: StatusFilter::All,
            page: Page::default(),
            log_store: LogStore::new(&dir.join("logs"), retention_days),
            is_running: false,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            run_trigger: String::new(),
            stick_to_bottom: true,
            status_message: String::new(),
            launch: LaunchOptions::default(),
            tray: None,
            pending_quit: false,
            tray_hint_shown: false,
            auto_update_handled: false,
            available_app_update: None,
            app_update_busy: false,
            app_update_status: "Not checked yet.".to_string(),
            autostart_sync: autostart::sync_enabled,
            window_size: crate::ui::widget::Size::new(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32),
            worker_cmd_tx,
            worker_event_tx,
            worker_event_rx,
            app_update_cmd_tx,
            fonts: Fonts::new().expect("system font must load in tests"),
            hovered_widget: None,
            pressed_widget: None,
            focused_widget: None,
            text_cursors: HashMap::new(),
            opened_picklist: None,
            picklist_hover: None,
            parents_scroll: 0.0,
            projects_scroll: 0.0,
            log_scroll: 0.0,
            settings_scroll: 0.0,
            side_effect_cmd_tx,
            side_effect_result_rx,
            app_update_result_rx,
            tray_event_rx: None,
            window_visible_request: None,
            quit_requested: false,
        }
    }

    #[test]
    fn text_width_uses_pixel_scale() {
        // Regression: advances were multiplied by the pixel size without
        // dividing by units-per-em, making every label thousands of
        // pixels wide.
        let fonts = Fonts::new().expect("system font must load");
        let title = fonts.text_width("SVN Update Assistant", 22.0);
        assert!(title > 150.0 && title < 340.0, "unexpected title width {title}");
        assert!(fonts.text_width("W", 14.0) > fonts.text_width("i", 14.0));
        let truncated = fonts.truncate_to_width("a very long project path label", 14.0, 60.0);
        assert!(truncated.ends_with('…'));
        assert!(fonts.text_width(&truncated, 14.0) <= 61.0);
    }

    #[test]
    fn scroll_area_reports_its_viewport_height() {
        // Regression: ScrollArea node size used a height of 0, collapsing
        // the project/log panels.
        let fonts = Fonts::new().expect("system font must load");
        let tall = WidgetNode::Column(crate::ui::layout::Column::new().push(WidgetNode::Leaf(
            Box::new(Text::new("row").size(14.0)),
        )));
        let scroll = WidgetNode::ScrollArea(Box::new(ScrollArea::new(tall, 300.0)));
        let size = node_size(&scroll, &fonts, 800.0, 0.0);
        assert_eq!(size.height, 300.0);
        assert_eq!(size.width, 800.0);
    }

    #[test]
    fn button_press_release_dispatches_pressed_event() {
        let fonts = Fonts::new().expect("system font must load");
        let mut root = WidgetNode::Column(
            crate::ui::layout::Column::new().push(WidgetNode::Leaf(Box::new(
                Button::new("Update All").id(WidgetKey::UpdateAll).pressed(true),
            ))),
        );
        let (boxes, _) = layout_tree(&root, &fonts, crate::ui::widget::Size::new(400.0, 200.0));
        // The button occupies the top-left box (after the column node).
        let button_box = boxes[1].1;
        let inside = Point::new(
            button_box.position.x + button_box.size.width / 2.0,
            button_box.position.y + button_box.size.height / 2.0,
        );
        let mut index = 0;
        let released = dispatch_event(
            &mut root,
            &boxes,
            &Event::MouseReleased(inside),
            inside,
            &mut index,
            0.0,
        );
        assert_eq!(released, WidgetEvent::ButtonPressed(WidgetKey::UpdateAll));
    }

    #[test]
    fn checkbox_press_release_dispatches_toggle() {
        let fonts = Fonts::new().expect("system font must load");
        let mut root = WidgetNode::Column(
            crate::ui::layout::Column::new().push(WidgetNode::Leaf(Box::new(
                crate::ui::widget::Checkbox::new("Webhook enabled")
                    .id(WidgetKey::WebhookEnabled)
                    .pressed(true),
            ))),
        );
        let (boxes, _) = layout_tree(&root, &fonts, crate::ui::widget::Size::new(400.0, 200.0));
        let checkbox_box = boxes[1].1;
        let inside = Point::new(
            checkbox_box.position.x + 30.0,
            checkbox_box.position.y + checkbox_box.size.height / 2.0,
        );
        let mut index = 0;
        let released = dispatch_event(
            &mut root,
            &boxes,
            &Event::MouseReleased(inside),
            inside,
            &mut index,
            0.0,
        );
        assert_eq!(
            released,
            WidgetEvent::CheckboxToggled(WidgetKey::WebhookEnabled, true)
        );

        // And the toggle applies to the persisted config value.
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        assert!(!app.config.webhook.enabled);
        assert!(app.apply_widget_event(released));
        assert!(app.config.webhook.enabled);
    }

    #[test]
    fn widget_events_drive_page_search_and_filter() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());

        assert!(app.apply_widget_event(WidgetEvent::ButtonPressed(WidgetKey::SettingsTab)));
        assert_eq!(app.page, Page::Settings);
        assert!(app.apply_widget_event(WidgetEvent::ButtonPressed(WidgetKey::ProjectsTab)));
        assert_eq!(app.page, Page::Projects);

        assert!(app.apply_widget_event(WidgetEvent::TextInputChanged(
            WidgetKey::SearchInput,
            "alpha".to_string(),
            5,
        )));
        assert_eq!(app.search, "alpha");

        // StatusFilter::all()[4] is Failed.
        assert!(app.apply_widget_event(WidgetEvent::PickListChanged(
            WidgetKey::StatusFilter,
            4,
        )));
        assert_eq!(app.status_filter, StatusFilter::Failed);
        assert!(app.opened_picklist.is_none());
    }

    #[test]
    fn tray_quit_while_idle_requests_quit() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.handle_message(AppMessage::TrayAction(TrayAction::Quit));
        assert!(app.quit_requested);
    }

    #[test]
    fn close_behavior_requires_tray_and_setting() {
        assert_eq!(close_behavior(true, true), CloseBehavior::HideToTray);
        assert_eq!(close_behavior(true, false), CloseBehavior::Exit);
        assert_eq!(close_behavior(false, true), CloseBehavior::Exit);
        assert_eq!(close_behavior(false, false), CloseBehavior::Exit);
    }

    #[test]
    fn app_update_install_blocking_rules() {
        assert!(app_update_install_blocked(true, false, false, true));
        assert!(app_update_install_blocked(false, true, false, true));
        assert!(app_update_install_blocked(false, false, true, true));
        assert!(app_update_install_blocked(false, false, false, false));
        assert!(!app_update_install_blocked(false, false, false, true));
    }
}
