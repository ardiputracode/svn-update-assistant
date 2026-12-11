/**
 * Purpose: Sending Windows toast notifications for finished updates.
 * Responsibility: Deciding, from the configured `NotificationMode` and the
 * project outcome, whether a per-project toast or a run-summary toast
 * should be shown, then displaying it through the WinRT toast API.
 * Flow: `main.rs` calls the `should_notify_*` predicates and `send_toast`.
 * Toast failures are returned as errors and only logged; they must never
 * abort or fail an update run.
 */
use crate::config::NotificationMode;
use crate::runner::ProjectStatus;

/// Whether a finished project should trigger a per-project toast.
pub fn should_notify_project(mode: NotificationMode, status: ProjectStatus) -> bool {
    match mode {
        NotificationMode::Every => true,
        NotificationMode::FailuresOnly => is_failure(status),
        NotificationMode::SummaryOnly => false,
        NotificationMode::FailuresAndSummary => is_failure(status),
        NotificationMode::Off => false,
    }
}

/// Whether the end of a run should trigger one summary toast.
pub fn should_notify_summary(mode: NotificationMode) -> bool {
    matches!(
        mode,
        NotificationMode::SummaryOnly | NotificationMode::FailuresAndSummary
    )
}

fn is_failure(status: ProjectStatus) -> bool {
    matches!(status, ProjectStatus::Failed | ProjectStatus::Cancelled)
}

/// Shows a Windows toast with the given title and body.
///
/// The work runs on a short-lived thread because the toast object is not
/// `Send` and its COM apartment must not leak into the caller's thread.
/// On non-Windows platforms this is a no-op that reports success.
pub fn send_toast(title: &str, body: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let title = title.to_string();
        let body = body.to_string();
        let handle = std::thread::spawn(move || -> Result<(), String> {
            use tauri_winrt_notification::Toast;
            // This app is unpackaged (no MSIX identity), so the well-known
            // PowerShell AppUserModelID is used; the toast then works
            // without installing a Start Menu shortcut first.
            Toast::new(Toast::POWERSHELL_APP_ID)
                .title(&title)
                .text1(&body)
                .show()
                .map_err(|err| format!("Toast failed: {err:?}"))
        });
        handle
            .join()
            .map_err(|_| "Toast thread panicked".to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
        Ok(())
    }
}

/// Sends the per-project finished toast: `"Alpha — succeeded (1.2s)"`.
pub fn notify_project(
    mode: NotificationMode,
    project_name: &str,
    status: ProjectStatus,
    duration_ms: u64,
) -> Result<(), String> {
    if !should_notify_project(mode, status) {
        return Ok(());
    }
    let seconds = duration_ms as f64 / 1000.0;
    send_toast(
        "SVN Update Assistant",
        &format!("{project_name} - {} ({seconds:.1}s)", status.label()),
    )
}

/// Sends the end-of-run summary toast with succeeded/failed counts.
pub fn notify_summary(
    mode: NotificationMode,
    succeeded: usize,
    failed: usize,
    cancelled: usize,
    skipped: usize,
) -> Result<(), String> {
    if !should_notify_summary(mode) {
        return Ok(());
    }
    send_toast(
        "SVN Update Assistant",
        &format!(
            "Done: {succeeded} succeeded, {failed} failed, {cancelled} cancelled, {skipped} skipped"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_notifies_for_every_project_outcome() {
        for status in [
            ProjectStatus::Succeeded,
            ProjectStatus::Failed,
            ProjectStatus::Cancelled,
            ProjectStatus::Skipped,
        ] {
            assert!(
                should_notify_project(NotificationMode::Every, status),
                "{status:?} must notify in Every mode"
            );
        }
    }

    #[test]
    fn failures_only_mode_notifies_only_for_failures() {
        assert!(should_notify_project(
            NotificationMode::FailuresOnly,
            ProjectStatus::Failed
        ));
        assert!(should_notify_project(
            NotificationMode::FailuresOnly,
            ProjectStatus::Cancelled
        ));
        assert!(!should_notify_project(
            NotificationMode::FailuresOnly,
            ProjectStatus::Succeeded
        ));
        assert!(!should_notify_project(
            NotificationMode::FailuresOnly,
            ProjectStatus::Skipped
        ));
    }

    #[test]
    fn summary_only_mode_suppresses_project_toasts() {
        assert!(!should_notify_project(
            NotificationMode::SummaryOnly,
            ProjectStatus::Succeeded
        ));
        assert!(!should_notify_project(
            NotificationMode::SummaryOnly,
            ProjectStatus::Failed
        ));
    }

    #[test]
    fn failures_and_summary_notifies_failures_but_not_successes() {
        assert!(should_notify_project(
            NotificationMode::FailuresAndSummary,
            ProjectStatus::Failed
        ));
        assert!(!should_notify_project(
            NotificationMode::FailuresAndSummary,
            ProjectStatus::Succeeded
        ));
    }

    #[test]
    fn off_mode_never_notifies() {
        for status in [
            ProjectStatus::Succeeded,
            ProjectStatus::Failed,
            ProjectStatus::Cancelled,
        ] {
            assert!(!should_notify_project(NotificationMode::Off, status));
        }
        assert!(!should_notify_summary(NotificationMode::Off));
    }

    #[test]
    fn summary_toast_only_for_summary_modes() {
        assert!(should_notify_summary(NotificationMode::SummaryOnly));
        assert!(should_notify_summary(NotificationMode::FailuresAndSummary));
        assert!(!should_notify_summary(NotificationMode::Every));
        assert!(!should_notify_summary(NotificationMode::FailuresOnly));
    }

    /// Manual smoke test: shows a real toast on the desktop. Run explicitly
    /// with `cargo test send_real_toast_smoke -- --ignored --nocapture`.
    #[test]
    #[ignore = "shows a real toast on the desktop; run manually"]
    fn send_real_toast_smoke() {
        send_toast("SVN Update Assistant", "Toast smoke test from cargo test")
            .expect("toast should be delivered");
    }

    #[test]
    fn suppressed_notifications_are_noop_successes() {
        // These must not attempt to show a toast (and must not fail a run).
        assert!(notify_project(
            NotificationMode::SummaryOnly,
            "Alpha",
            ProjectStatus::Failed,
            1200
        )
        .is_ok());
        assert!(notify_summary(NotificationMode::Every, 1, 0, 0, 0).is_ok());
        assert!(notify_summary(NotificationMode::Off, 1, 0, 0, 0).is_ok());
    }
}
