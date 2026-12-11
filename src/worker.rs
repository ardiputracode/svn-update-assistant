/**
 * Purpose: Bridging the framework-independent runner into the Iced runtime.
 * Responsibility: Forwarding `WorkerEvent`s from `runner::run_all` into an
 * Iced `Task` (via `Task::sip` on a `sipper` stream) so progress streams
 * into `update` as messages instead of being polled, and providing the
 * same loop as a plain async collector for tests.
 * Flow: `main.rs` builds a `RunRequest`, calls `straw`, and maps progress
 * to `Message::WorkerProgress`. Cancellation is cooperative: the UI sets
 * the shared `AtomicBool` and the runner kills the current child itself,
 * so no task-abort plumbing is needed.
 */
use crate::runner::{run_all, RunRequest, RunSummary, WorkerEvent};
use iced::task::{sipper, Straw};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Creates the Iced straw that runs a request and streams its events.
///
/// The finished output is `Result<(), String>`: `Ok` when the run loop
/// completed, `Err` when the runner plumbing itself failed. Per-project
/// outcomes are reported through the progress events, not this result.
pub fn straw(request: RunRequest, cancel: Arc<AtomicBool>) -> impl Straw<(), WorkerEvent, String> {
    sipper(async move |mut progress| {
        let (tx, mut rx) = mpsc::channel::<WorkerEvent>(64);
        let runner_cancel = cancel.clone();
        let runner = tokio::spawn(run_all(request, runner_cancel, tx));

        while let Some(event) = rx.recv().await {
            // `send` is infallible in the sipper API; if the UI goes away
            // the event is simply dropped and the runner still finishes.
            progress.send(event).await;
        }

        match runner.await {
            Ok(_summary) => Ok(()),
            Err(err) => Err(format!("Update runner task failed: {err}")),
        }
    })
}

/// Runs a request to completion while collecting every event.
///
/// This is the same forwarding loop as `straw`, without the Iced runtime,
/// so tests can verify ordering and cancellation directly.
#[allow(dead_code)] // test/entry-point surface; the GUI uses `straw`
pub async fn collect(request: RunRequest, cancel: Arc<AtomicBool>) -> Vec<WorkerEvent> {
    let (tx, mut rx) = mpsc::channel::<WorkerEvent>(128);
    let handle = tokio::spawn(run_all(request, cancel, tx));
    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        events.push(event);
    }
    let _: RunSummary = handle.await.expect("runner task must not panic");
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::{ProjectTask, WorkerEvent};
    use std::path::PathBuf;

    #[test]
    fn straw_can_be_constructed_without_running() {
        // Constructing the straw must be lazy: it only spawns the runner
        // once Iced polls it. This guards against accidental eager work
        // (or panics outside a runtime) in the constructor.
        let request = RunRequest {
            exe_path: PathBuf::from("unused.exe"),
            projects: vec![ProjectTask {
                name: "Alpha".to_string(),
                path: PathBuf::from("Alpha"),
            }],
            trigger: "test".to_string(),
        };
        let _straw = straw(request, Arc::new(AtomicBool::new(false)));
    }

    #[tokio::test]
    async fn collect_streams_events_until_run_finished() {
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("Alpha");
        std::fs::create_dir_all(project_path.join(".svn")).unwrap();

        // A missing executable exercises the full event flow without
        // spawning anything.
        let request = RunRequest {
            exe_path: dir.path().join("missing.exe"),
            projects: vec![ProjectTask {
                name: "Alpha".to_string(),
                path: project_path,
            }],
            trigger: "test".to_string(),
        };

        let events = collect(request, Arc::new(AtomicBool::new(false))).await;

        assert!(matches!(
            events.first(),
            Some(WorkerEvent::LogLine(line)) if line.contains("not found")
        ));
        assert!(matches!(
            events.last(),
            Some(WorkerEvent::RunFinished { summary, .. }) if summary.failed == 1
        ));
        // Events arrive in the documented order.
        let kinds: Vec<&str> = events
            .iter()
            .map(|event| match event {
                WorkerEvent::ProjectStarted { .. } => "started",
                WorkerEvent::LogLine(_) => "log",
                WorkerEvent::ProjectFinished { .. } => "finished",
                WorkerEvent::RunFinished { .. } => "run_finished",
            })
            .collect();
        assert_eq!(
            kinds,
            vec!["log", "started", "finished", "log", "run_finished"]
        );
    }
}
