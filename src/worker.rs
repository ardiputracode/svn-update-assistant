/**
 * Purpose: Bridging the framework-independent runner into the background
 * tokio runtime (replacing the Iced `Task::sip` / `sipper` bridge).
 * Responsibility: Spawning `runner::run_all` on the tokio runtime and
 * streaming its `WorkerEvent`s back to the UI through an mpsc channel.
 * Flow: `main.rs` sends `WorkerCommand::StartRun` (request + cancel flag
 * + event sender) to the runtime thread, which spawns `runner::run_all`;
 * the UI polls the event channel. Cancellation is cooperative: the UI
 * sets the shared `AtomicBool` and the runner kills the current child
 * itself.
 */
use crate::runner::{run_all, RunRequest, RunSummary, WorkerEvent};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Commands sent from the UI thread to the background tokio runtime.
pub enum WorkerCommand {
    StartRun {
        request: RunRequest,
        cancel: Arc<AtomicBool>,
        event_tx: mpsc::Sender<WorkerEvent>,
    },
}

/// Runs a request to completion while collecting every event.
/// Test-only helper (the GUI uses the command channel instead).
#[allow(dead_code)]
///
/// This is the same forwarding loop the GUI thread uses, without the
/// window, so tests can verify ordering and cancellation directly.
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
