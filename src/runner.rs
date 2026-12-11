/**
 * Purpose: Running TortoiseProc.exe updates strictly one project at a time.
 * Responsibility: Validating the executable, spawning
 * `/command:update /path:"<folder>" /closeonend:1` per project, forwarding
 * child output as log lines, honoring cooperative cancellation by killing
 * the current child, and reporting inferred outcomes as worker events.
 * Flow: `worker.rs` drives this module over an mpsc channel; the UI in
 * `main.rs` never spawns processes directly. A clean process exit is
 * recorded as inferred success because TortoiseProc's GUI exposes no
 * structured result (conflicts keep its dialog — and process — open).
 */
use chrono::{Local, SecondsFormat};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

/// One project queued for update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectTask {
    pub name: String,
    pub path: PathBuf,
}

/// A complete update run request.
#[derive(Debug, Clone)]
pub struct RunRequest {
    pub exe_path: PathBuf,
    pub projects: Vec<ProjectTask>,
    /// What started the run ("toolbar", "single project", "test", ...).
    pub trigger: String,
}

/// Outcome of a single project. `Succeeded` is inferred from a clean exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectStatus {
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

impl ProjectStatus {
    /// Stable machine-readable status used in logs and webhooks.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProjectStatus::Succeeded => "succeeded",
            ProjectStatus::Failed => "failed",
            ProjectStatus::Cancelled => "cancelled",
            ProjectStatus::Skipped => "skipped",
        }
    }

    /// Human-readable label shown in the project list.
    pub fn label(&self) -> &'static str {
        match self {
            ProjectStatus::Succeeded => "Succeeded",
            ProjectStatus::Failed => "Failed",
            ProjectStatus::Cancelled => "Cancelled",
            ProjectStatus::Skipped => "Skipped",
        }
    }

    /// Short symbol shown before the label in the project list.
    pub fn symbol(&self) -> &'static str {
        match self {
            ProjectStatus::Succeeded => "✓",
            ProjectStatus::Failed => "✗",
            ProjectStatus::Cancelled => "■",
            ProjectStatus::Skipped => "↷",
        }
    }
}

/// Tallies for a finished run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunSummary {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub skipped: usize,
}

impl RunSummary {
    fn record(&mut self, status: ProjectStatus) {
        match status {
            ProjectStatus::Succeeded => self.succeeded += 1,
            ProjectStatus::Failed => self.failed += 1,
            ProjectStatus::Cancelled => self.cancelled += 1,
            ProjectStatus::Skipped => self.skipped += 1,
        }
    }

    /// One-line human-readable summary for logs and toasts.
    pub fn describe(&self) -> String {
        format!(
            "{} succeeded, {} failed, {} cancelled, {} skipped (of {})",
            self.succeeded, self.failed, self.cancelled, self.skipped, self.total
        )
    }
}

/// Events streamed from the runner to the UI, in order.
#[derive(Debug, Clone)]
pub enum WorkerEvent {
    ProjectStarted {
        name: String,
        path: PathBuf,
    },
    LogLine(String),
    ProjectFinished {
        name: String,
        path: PathBuf,
        status: ProjectStatus,
        started_at: String,
        finished_at: String,
        duration_ms: u64,
        message: String,
    },
    RunFinished {
        summary: RunSummary,
        cancelled: bool,
        started_at: String,
        finished_at: String,
        duration_ms: u64,
    },
}

/// Current local time as RFC 3339 with second precision.
pub fn now_rfc3339() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

async fn emit(tx: &mpsc::Sender<WorkerEvent>, event: WorkerEvent) -> bool {
    tx.send(event).await.is_ok()
}

/// Runs every queued project sequentially, streaming events to `tx`.
///
/// Validation comes first (parity with the `.bat`): when the executable is
/// missing, every project is finished as `Failed` without spawning anything.
/// Setting `cancel` kills the currently running child; projects that have
/// not started yet are finished as `Skipped`. The returned summary matches
/// the `RunFinished` event emitted as the last event.
pub async fn run_all(
    request: RunRequest,
    cancel: Arc<AtomicBool>,
    tx: mpsc::Sender<WorkerEvent>,
) -> RunSummary {
    let run_started_at = now_rfc3339();
    let run_instant = std::time::Instant::now();
    let mut summary = RunSummary {
        total: request.projects.len(),
        ..RunSummary::default()
    };

    if !request.exe_path.is_file() {
        let _ = emit(
            &tx,
            WorkerEvent::LogLine(format!(
                "TortoiseProc.exe not found at: {}",
                request.exe_path.display()
            )),
        )
        .await;
        for project in &request.projects {
            let now = now_rfc3339();
            let _ = emit(
                &tx,
                WorkerEvent::ProjectStarted {
                    name: project.name.clone(),
                    path: project.path.clone(),
                },
            )
            .await;
            summary.record(ProjectStatus::Failed);
            let _ = emit(
                &tx,
                WorkerEvent::ProjectFinished {
                    name: project.name.clone(),
                    path: project.path.clone(),
                    status: ProjectStatus::Failed,
                    started_at: now.clone(),
                    finished_at: now,
                    duration_ms: 0,
                    message: "TortoiseProc.exe not found".to_string(),
                },
            )
            .await;
        }
        finish_run(&tx, &summary, false, &run_started_at, run_instant).await;
        return summary;
    }

    let _ = emit(
        &tx,
        WorkerEvent::LogLine(format!(
            "Run started (trigger: {}), {} project(s) queued.",
            request.trigger,
            request.projects.len()
        )),
    )
    .await;

    let mut cancelled = false;
    for project in &request.projects {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
        }
        if cancelled {
            summary.record(ProjectStatus::Skipped);
            let now = now_rfc3339();
            let _ = emit(
                &tx,
                WorkerEvent::ProjectFinished {
                    name: project.name.clone(),
                    path: project.path.clone(),
                    status: ProjectStatus::Skipped,
                    started_at: now.clone(),
                    finished_at: now,
                    duration_ms: 0,
                    message: "Skipped because the run was stopped".to_string(),
                },
            )
            .await;
            continue;
        }

        let started_at = now_rfc3339();
        let instant = std::time::Instant::now();
        let _ = emit(
            &tx,
            WorkerEvent::ProjectStarted {
                name: project.name.clone(),
                path: project.path.clone(),
            },
        )
        .await;
        let _ = emit(
            &tx,
            WorkerEvent::LogLine(format!(
                "Updating {} ({}) ...",
                project.name,
                project.path.display()
            )),
        )
        .await;

        let (status, message) = run_one(&request.exe_path, project, &cancel, &tx).await;
        if status == ProjectStatus::Cancelled {
            cancelled = true;
        }
        summary.record(status);
        let duration_ms = instant.elapsed().as_millis() as u64;
        // The per-project summary line is composed by the UI from the
        // `ProjectFinished` event (status + message + duration), so the
        // runner does not emit a duplicate LogLine here.
        let _ = emit(
            &tx,
            WorkerEvent::ProjectFinished {
                name: project.name.clone(),
                path: project.path.clone(),
                status,
                started_at,
                finished_at: now_rfc3339(),
                duration_ms,
                message,
            },
        )
        .await;
    }

    finish_run(&tx, &summary, cancelled, &run_started_at, run_instant).await;
    summary
}

/// Emits the closing log line and the final `RunFinished` event.
async fn finish_run(
    tx: &mpsc::Sender<WorkerEvent>,
    summary: &RunSummary,
    cancelled: bool,
    started_at: &str,
    instant: std::time::Instant,
) {
    let prefix = if cancelled {
        "Run stopped by user"
    } else {
        "Run finished"
    };
    let _ = emit(
        tx,
        WorkerEvent::LogLine(format!("{prefix}: {}", summary.describe())),
    )
    .await;
    let _ = emit(
        tx,
        WorkerEvent::RunFinished {
            summary: *summary,
            cancelled,
            started_at: started_at.to_string(),
            finished_at: now_rfc3339(),
            duration_ms: instant.elapsed().as_millis() as u64,
        },
    )
    .await;
}

/// Builds the `/path:` argument exactly like the `.bat` file does:
/// `/path:"<folder>"`. The quotes around the folder only (not around the
/// whole token) are essential: TortoiseProc parses the value after
/// `/path:` itself — quoted runs to the closing quote, unquoted ends at
/// the first space. Without them, a path such as
/// `D:\Soundpack All Project\A9` is truncated to `D:\Soundpack` and
/// TortoiseSVN reports "None of the targets are working copies".
/// Windows paths can never contain a double-quote, so this is safe.
fn path_argument(path: &std::path::Path) -> String {
    format!("/path:\"{}\"", path.display())
}

/// Spawns TortoiseProc for one project and waits for it, forwarding output.
///
/// Returns the inferred status and a short message. Cancellation kills the
/// child process so a `Stop` never leaves a stub (or dialog) hanging.
async fn run_one(
    exe_path: &std::path::Path,
    project: &ProjectTask,
    cancel: &Arc<AtomicBool>,
    tx: &mpsc::Sender<WorkerEvent>,
) -> (ProjectStatus, String) {
    let mut command = Command::new(exe_path);
    command.arg("/command:update");
    // On Windows, pass the /path: token literally (raw_arg bypasses the
    // standard quoting that would wrap the whole token in quotes and
    // break TortoiseProc's own parser). Elsewhere, argv needs no quoting.
    #[cfg(windows)]
    {
        command.raw_arg(path_argument(&project.path));
    }
    #[cfg(not(windows))]
    {
        command.arg(format!("/path:{}", project.path.display()));
    }
    command
        .arg("/closeonend:1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            return (
                ProjectStatus::Failed,
                format!("Failed to start TortoiseProc.exe: {err}"),
            );
        }
    };

    // Forward stdout/stderr lines as log events without blocking the wait.
    // TortoiseProc's GUI normally writes nothing; a console stub does.
    let (line_tx, mut line_rx) = mpsc::unbounded_channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        spawn_line_reader(stdout, line_tx.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_line_reader(stderr, line_tx.clone());
    }
    drop(line_tx);

    let outcome = wait_for_child(&mut child, cancel, &mut line_rx, tx).await;

    // Drain whatever the readers still had buffered after exit, briefly.
    let drain_deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(300);
    while let Ok(Some(line)) = tokio::time::timeout_at(drain_deadline, line_rx.recv()).await {
        let _ = emit(tx, WorkerEvent::LogLine(line)).await;
    }

    outcome
}

/// Waits for the child, forwarding output lines, until exit or cancellation.
async fn wait_for_child(
    child: &mut Child,
    cancel: &Arc<AtomicBool>,
    line_rx: &mut mpsc::UnboundedReceiver<String>,
    tx: &mpsc::Sender<WorkerEvent>,
) -> (ProjectStatus, String) {
    loop {
        // Check cancellation and exit before blocking on output so Stop is
        // responsive even when the child produces no output at all.
        if cancel.load(Ordering::SeqCst) {
            match child.kill().await {
                Ok(()) => {}
                Err(err) => {
                    let _ = emit(
                        tx,
                        WorkerEvent::LogLine(format!(
                            "Failed to kill the running update process: {err}"
                        )),
                    )
                    .await;
                }
            }
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), child.wait()).await;
            return (
                ProjectStatus::Cancelled,
                "Stopped by user; update process was terminated".to_string(),
            );
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    (
                        ProjectStatus::Succeeded,
                        "completed (inferred from clean exit)".to_string(),
                    )
                } else {
                    let detail = status
                        .code()
                        .map(|code| format!("exit code {code}"))
                        .unwrap_or_else(|| "terminated by signal".to_string());
                    (ProjectStatus::Failed, format!("update failed ({detail})"))
                };
            }
            Ok(None) => {}
            Err(err) => {
                return (
                    ProjectStatus::Failed,
                    format!("Failed while waiting for TortoiseProc.exe: {err}"),
                );
            }
        }

        // Wait for the next output line, but wake periodically to re-check
        // cancellation and process exit.
        match tokio::time::timeout(std::time::Duration::from_millis(50), line_rx.recv()).await {
            Ok(Some(line)) => {
                let _ = emit(tx, WorkerEvent::LogLine(line)).await;
            }
            Ok(None) => {
                // Readers finished; sleep briefly then loop to check exit.
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            Err(_elapsed) => {}
        }
    }
}

/// Reads a child stream line by line and forwards each line to the channel.
fn spawn_line_reader<R>(stream: R, tx: mpsc::UnboundedSender<String>)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    /// Compiles the stub executable once per test process. Returns `None`
    /// when no `rustc` is available (the test then skips itself).
    fn stub_exe() -> Option<PathBuf> {
        static STUB: OnceLock<Option<PathBuf>> = OnceLock::new();
        STUB.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("svn-stub-{}", std::process::id()));
            std::fs::create_dir_all(&dir).ok()?;
            let src = dir.join("stub.rs");
            let exe = dir.join("stub.exe");
            std::fs::write(
                &src,
                r#"
use std::env;
use std::io::Write;

extern "system" {
    fn GetCommandLineW() -> *const u16;
}

/// Reads the raw process command line the way TortoiseProc sees it.
fn raw_command_line() -> String {
    unsafe {
        let p = GetCommandLineW();
        if p.is_null() {
            return String::new();
        }
        let mut s = String::new();
        let mut i = 0usize;
        while *p.add(i) != 0 {
            s.push(char::from_u32(*p.add(i) as u32).unwrap_or('?'));
            i += 1;
        }
        s
    }
}

/// Mimics TortoiseProc's own /path: parsing: a quoted value runs to the
/// closing quote, an unquoted value ends at the first space. This is the
/// behavior that truncated `D:\Soundpack All Project\A9` to
/// `D:\Soundpack` ("None of the targets are working copies").
fn tortoise_path_value(cmdline: &str) -> String {
    let Some(pos) = cmdline.find("/path:") else {
        return String::new();
    };
    let rest = &cmdline[pos + 6..];
    if let Some(quoted) = rest.strip_prefix('"') {
        match quoted.find('"') {
            Some(end) => quoted[..end].to_string(),
            None => quoted.to_string(),
        }
    } else {
        rest.split(' ').next().unwrap_or("").to_string()
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    println!("STUB ARGS: {}", args[1..].join(" "));
    println!("TORTPATH:{}", tortoise_path_value(&raw_command_line()));
    let _ = std::io::stdout().flush();
    let joined = args.join(" ");
    if joined.contains("slow") {
        println!("STUB SLEEPING");
        let _ = std::io::stdout().flush();
        std::thread::sleep(std::time::Duration::from_secs(60));
        println!("STUB WOKE UP");
    } else if joined.contains("fail") {
        eprintln!("STUB ERROR LINE");
        let _ = std::io::stderr().flush();
        std::process::exit(3);
    } else {
        println!("STUB OK");
    }
    let _ = std::io::stdout().flush();
}
"#,
            )
            .ok()?;
            let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
            let status = std::process::Command::new(&rustc)
                .args(["-O", src.to_str()?, "-o", exe.to_str()?])
                .status()
                .ok()?;
            if status.success() && exe.is_file() {
                Some(exe)
            } else {
                None
            }
        })
        .clone()
    }

    fn project(root: &std::path::Path, name: &str) -> ProjectTask {
        let path = root.join(name);
        std::fs::create_dir_all(path.join(".svn")).unwrap();
        ProjectTask {
            name: name.to_string(),
            path,
        }
    }

    /// Runs `run_all` to completion, collecting every event.
    async fn collect(
        request: RunRequest,
        cancel: Arc<AtomicBool>,
    ) -> (Vec<WorkerEvent>, RunSummary) {
        let (tx, mut rx) = mpsc::channel(128);
        let handle = tokio::spawn(run_all(request, cancel, tx));
        let mut events = Vec::new();
        while let Some(event) = rx.recv().await {
            events.push(event);
        }
        let summary = handle.await.unwrap();
        (events, summary)
    }

    fn finished_statuses(events: &[WorkerEvent]) -> Vec<(String, ProjectStatus)> {
        events
            .iter()
            .filter_map(|event| match event {
                WorkerEvent::ProjectFinished { name, status, .. } => Some((name.clone(), *status)),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn runs_projects_sequentially_with_expected_arguments() {
        let Some(exe) = stub_exe() else {
            eprintln!("rustc unavailable; skipping stub test");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let request = RunRequest {
            exe_path: exe,
            projects: vec![
                project(dir.path(), "proj-ok-a"),
                project(dir.path(), "proj-fail-b"),
                project(dir.path(), "proj-ok-c"),
            ],
            trigger: "test".to_string(),
        };

        let (events, summary) = collect(request, Arc::new(AtomicBool::new(false))).await;

        // Strictly sequential: each project starts only after the previous
        // one finished.
        let sequence: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                WorkerEvent::ProjectStarted { name, .. } => Some(format!("start:{name}")),
                WorkerEvent::ProjectFinished { name, status, .. } => {
                    Some(format!("finish:{name}:{}", status.as_str()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            sequence,
            vec![
                "start:proj-ok-a",
                "finish:proj-ok-a:succeeded",
                "start:proj-fail-b",
                "finish:proj-fail-b:failed",
                "start:proj-ok-c",
                "finish:proj-ok-c:succeeded",
            ]
        );
        assert_eq!(summary.succeeded, 2);
        assert_eq!(summary.failed, 1);

        // The runner must pass the same arguments as the .bat file.
        let log_text: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                WorkerEvent::LogLine(line) => Some(line.clone()),
                _ => None,
            })
            .collect();
        let stub_args = log_text
            .iter()
            .find(|line| line.contains("STUB ARGS:"))
            .cloned()
            .unwrap_or_default();
        assert!(stub_args.contains("/command:update"), "args: {stub_args}");
        assert!(stub_args.contains("/path:"), "args: {stub_args}");
        assert!(stub_args.contains("/closeonend:1"), "args: {stub_args}");
        // Stdout and stderr of the child both become log lines.
        assert!(
            log_text.iter().any(|l| l.contains("STUB OK")),
            "{log_text:?}"
        );
        assert!(
            log_text.iter().any(|l| l.contains("STUB ERROR LINE")),
            "stderr line missing: {log_text:?}"
        );
        // Last event is RunFinished matching the returned summary.
        match events.last() {
            Some(WorkerEvent::RunFinished {
                summary: event_summary,
                cancelled: false,
                ..
            }) => assert_eq!(*event_summary, summary),
            other => panic!("last event must be RunFinished, got: {other:?}"),
        }
    }

    /// Regression test: a working-copy path containing spaces must reach
    /// TortoiseProc as ONE target. The stub parses the raw command line
    /// exactly like TortoiseProc (quoted `/path:"..."` runs to the closing
    /// quote; unquoted ends at the first space), which previously
    /// truncated `D:\Soundpack All Project\A9` to `D:\Soundpack` and made
    /// TortoiseSVN report "None of the targets are working copies".
    #[tokio::test]
    async fn path_with_spaces_is_passed_as_single_quoted_target() {
        let Some(exe) = stub_exe() else {
            eprintln!("rustc unavailable; skipping stub test");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let spaced_root = dir.path().join("Soundpack All Project");
        let task = project(&spaced_root, "proj-ok-a");
        let expected_path = task.path.clone();
        let request = RunRequest {
            exe_path: exe,
            projects: vec![task],
            trigger: "test".to_string(),
        };

        let (events, summary) = collect(request, Arc::new(AtomicBool::new(false))).await;

        assert_eq!(summary.succeeded, 1, "events: {events:?}");
        let expected_line = format!("TORTPATH:{}", expected_path.display());
        assert!(
            events.iter().any(|event| matches!(
                event,
                WorkerEvent::LogLine(line) if line == &expected_line
            )),
            "Tortoise-style /path: parsing must recover the full spaced path \
             ({expected_line:?}); events: {events:?}"
        );
    }

    #[tokio::test]
    async fn missing_executable_fails_every_project_without_spawning() {
        let dir = tempfile::tempdir().unwrap();
        let request = RunRequest {
            exe_path: dir.path().join("no-such-TortoiseProc.exe"),
            projects: vec![project(dir.path(), "one"), project(dir.path(), "two")],
            trigger: "test".to_string(),
        };

        let (events, summary) = collect(request, Arc::new(AtomicBool::new(false))).await;

        assert_eq!(summary.failed, 2);
        assert_eq!(summary.total, 2);
        let statuses = finished_statuses(&events);
        assert_eq!(
            statuses,
            vec![
                ("one".to_string(), ProjectStatus::Failed),
                ("two".to_string(), ProjectStatus::Failed),
            ]
        );
        assert!(events.iter().any(|event| matches!(
            event,
            WorkerEvent::LogLine(line) if line.contains("not found")
        )));
    }

    #[tokio::test]
    async fn cancel_kills_running_stub_and_skips_remaining() {
        let Some(exe) = stub_exe() else {
            eprintln!("rustc unavailable; skipping stub test");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let request = RunRequest {
            exe_path: exe,
            projects: vec![
                project(dir.path(), "proj-slow-a"),
                project(dir.path(), "proj-ok-b"),
            ],
            trigger: "test".to_string(),
        };
        let cancel = Arc::new(AtomicBool::new(false));

        let (tx, mut rx) = mpsc::channel(128);
        let cancel_for_run = cancel.clone();
        let handle = tokio::spawn(run_all(request, cancel_for_run, tx));

        // Wait until the slow project has started, then request Stop.
        let started_at = std::time::Instant::now();
        let mut saw_started = false;
        let mut events = Vec::new();
        while let Some(event) = rx.recv().await {
            if matches!(event, WorkerEvent::ProjectStarted { .. }) && !saw_started {
                saw_started = true;
                cancel.store(true, Ordering::SeqCst);
            }
            let done = matches!(event, WorkerEvent::RunFinished { .. });
            events.push(event);
            if done {
                break;
            }
        }
        let summary = tokio::time::timeout(std::time::Duration::from_secs(20), handle)
            .await
            .expect("run must finish promptly after cancel")
            .unwrap();

        assert!(saw_started);
        assert!(
            started_at.elapsed() < std::time::Duration::from_secs(30),
            "cancel must kill the 60s stub quickly"
        );
        assert_eq!(summary.cancelled, 1);
        assert_eq!(summary.skipped, 1);
        assert_eq!(
            finished_statuses(&events),
            vec![
                ("proj-slow-a".to_string(), ProjectStatus::Cancelled),
                ("proj-ok-b".to_string(), ProjectStatus::Skipped),
            ]
        );
    }

    #[tokio::test]
    async fn empty_run_finishes_with_zero_summary() {
        let request = RunRequest {
            exe_path: PathBuf::from("whatever.exe"),
            projects: Vec::new(),
            trigger: "test".to_string(),
        };
        let (events, summary) = collect(request, Arc::new(AtomicBool::new(false))).await;
        assert_eq!(summary, RunSummary::default());
        assert!(matches!(
            events.last(),
            Some(WorkerEvent::RunFinished {
                cancelled: false,
                ..
            })
        ));
    }

    #[test]
    fn status_strings_are_stable() {
        assert_eq!(ProjectStatus::Succeeded.as_str(), "succeeded");
        assert_eq!(ProjectStatus::Failed.as_str(), "failed");
        assert_eq!(ProjectStatus::Cancelled.as_str(), "cancelled");
        assert_eq!(ProjectStatus::Skipped.as_str(), "skipped");
        assert_eq!(ProjectStatus::Succeeded.label(), "Succeeded");
    }
}
