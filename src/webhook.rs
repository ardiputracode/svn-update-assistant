/**
 * Purpose: POSTing generic JSON events to a user-configured HTTP endpoint.
 * Responsibility: Building the `project_finished` / `run_finished` payloads,
 * sending them with reqwest under a timeout with exactly one retry, and
 * honoring the enabled flag plus per-event toggles.
 * Flow: `main.rs` builds payloads from worker events; failures are returned
 * as errors and only logged — a broken webhook must never abort a run.
 */
use crate::config::WebhookSettings;
use crate::runner::{ProjectStatus, RunSummary};
use serde::Serialize;
use std::time::Duration;

/// Event name sent when a single project finishes.
pub const EVENT_PROJECT_FINISHED: &str = "project_finished";
/// Event name sent when a whole run finishes.
pub const EVENT_RUN_FINISHED: &str = "run_finished";

/// JSON payload POSTed to the configured webhook URL.
///
/// Field names are camelCase (`projectName`, `startedAt`, ...) to match the
/// generic webhook contract from the plan.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WebhookPayload {
    pub event: String,
    #[serde(rename = "projectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(rename = "projectPath", skip_serializing_if = "Option::is_none")]
    pub project_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "finishedAt")]
    pub finished_at: String,
    #[serde(rename = "durationMs")]
    pub duration_ms: u64,
    pub trigger: String,
}

impl WebhookPayload {
    /// Builds a `project_finished` payload for one project outcome.
    pub fn project_finished(
        project_name: &str,
        project_path: &str,
        status: ProjectStatus,
        started_at: String,
        finished_at: String,
        duration_ms: u64,
        trigger: &str,
    ) -> Self {
        Self {
            event: EVENT_PROJECT_FINISHED.to_string(),
            project_name: Some(project_name.to_string()),
            project_path: Some(project_path.to_string()),
            status: Some(status.as_str().to_string()),
            started_at,
            finished_at,
            duration_ms,
            trigger: trigger.to_string(),
        }
    }

    /// Builds a `run_finished` payload summarizing a whole run. The status
    /// is `cancelled` when the user stopped the run, `failed` when at least
    /// one project failed, and `succeeded` otherwise.
    pub fn run_finished(
        summary: &RunSummary,
        cancelled: bool,
        started_at: String,
        finished_at: String,
        duration_ms: u64,
        trigger: &str,
    ) -> Self {
        let status = if cancelled {
            "cancelled"
        } else if summary.failed > 0 {
            "failed"
        } else {
            "succeeded"
        };
        Self {
            event: EVENT_RUN_FINISHED.to_string(),
            project_name: None,
            project_path: None,
            status: Some(status.to_string()),
            started_at,
            finished_at,
            duration_ms,
            trigger: trigger.to_string(),
        }
    }

    /// Builds a synthetic `run_finished` payload for the settings Test button.
    pub fn test(trigger: &str) -> Self {
        let now = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        Self {
            event: EVENT_RUN_FINISHED.to_string(),
            project_name: None,
            project_path: None,
            status: Some("test".to_string()),
            started_at: now.clone(),
            finished_at: now,
            duration_ms: 0,
            trigger: trigger.to_string(),
        }
    }
}

/// Whether the given event should be sent under these settings.
pub fn event_enabled(settings: &WebhookSettings, event: &str) -> bool {
    settings.enabled
        && !settings.url.trim().is_empty()
        && settings.events.iter().any(|e| e == event)
}

/// Sends one payload, retrying exactly once after a short delay.
///
/// Returns `Ok(())` without sending when the webhook is disabled, the URL
/// is empty, or the event is toggled off. Transport failures and non-2xx
/// responses are returned as errors after the retry.
pub async fn send(settings: &WebhookSettings, payload: &WebhookPayload) -> Result<(), String> {
    if !event_enabled(settings, &payload.event) {
        return Ok(());
    }
    let timeout = Duration::from_secs(settings.timeout_secs.max(1));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|err| format!("Webhook client build failed: {err}"))?;

    let mut last_error = String::new();
    for attempt in 0..=1 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        match client.post(&settings.url).json(payload).send().await {
            Ok(response) if response.status().is_success() => return Ok(()),
            Ok(response) => {
                last_error = format!(
                    "Webhook POST {} returned HTTP {}",
                    payload.event,
                    response.status()
                );
            }
            Err(err) => {
                last_error = format!("Webhook POST {} failed: {err}", payload.event);
            }
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn settings_for(url: String) -> WebhookSettings {
        WebhookSettings {
            enabled: true,
            url,
            events: vec![
                EVENT_PROJECT_FINISHED.to_string(),
                EVENT_RUN_FINISHED.to_string(),
            ],
            timeout_secs: 2,
        }
    }

    fn sample_project_payload() -> WebhookPayload {
        WebhookPayload::project_finished(
            "Alpha",
            r"D:\All Projects\Alpha",
            ProjectStatus::Succeeded,
            "2026-12-11T10:00:00+07:00".to_string(),
            "2026-12-11T10:00:03+07:00".to_string(),
            3000,
            "toolbar",
        )
    }

    #[test]
    fn payload_serializes_with_camel_case_fields() {
        let json = serde_json::to_value(sample_project_payload()).unwrap();
        assert_eq!(json["event"], "project_finished");
        assert_eq!(json["projectName"], "Alpha");
        assert_eq!(json["projectPath"], r"D:\All Projects\Alpha");
        assert_eq!(json["status"], "succeeded");
        assert_eq!(json["startedAt"], "2026-12-11T10:00:00+07:00");
        assert_eq!(json["finishedAt"], "2026-12-11T10:00:03+07:00");
        assert_eq!(json["durationMs"], 3000);
        assert_eq!(json["trigger"], "toolbar");
    }

    #[test]
    fn run_finished_status_reflects_outcome() {
        let mut summary = RunSummary::default();
        let payload = |summary: &RunSummary, cancelled: bool| {
            WebhookPayload::run_finished(
                summary,
                cancelled,
                "2026-12-11T10:00:00+07:00".to_string(),
                "2026-12-11T10:01:00+07:00".to_string(),
                60_000,
                "toolbar",
            )
        };

        assert_eq!(
            payload(&summary, false).status.as_deref(),
            Some("succeeded")
        );
        summary.failed = 1;
        assert_eq!(payload(&summary, false).status.as_deref(), Some("failed"));
        assert_eq!(payload(&summary, true).status.as_deref(), Some("cancelled"));
        // Run payloads carry no single-project fields.
        let json = serde_json::to_value(payload(&summary, false)).unwrap();
        assert!(json.get("projectName").is_none());
        assert!(json.get("projectPath").is_none());
    }

    #[test]
    fn disabled_or_unconfigured_webhook_never_sends_but_succeeds() {
        let payload = sample_project_payload();
        let mut disabled = settings_for("http://127.0.0.1:1/hook".to_string());
        disabled.enabled = false;
        assert!(!event_enabled(&disabled, payload.event.as_str()));

        // Even with an unreachable URL, a disabled webhook is a local no-op;
        // exercised through the async path in the tokio test below.
        let mut no_url = settings_for(String::new());
        no_url.enabled = true;
        assert!(!event_enabled(&no_url, payload.event.as_str()));

        let mut event_off = settings_for("http://127.0.0.1:1/hook".to_string());
        event_off.events = vec![EVENT_RUN_FINISHED.to_string()];
        assert!(!event_enabled(&event_off, EVENT_PROJECT_FINISHED));
        assert!(event_enabled(&event_off, EVENT_RUN_FINISHED));
    }

    /// Starts a one-shot HTTP server on loopback that captures the request
    /// and replies with the given status code. Returns (url, receiver).
    fn start_capture_server(status_code: u16) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).into_owned();
                let _ = tx.send(request);
                let reason = if status_code == 200 { "OK" } else { "Error" };
                let body = "{}";
                let response = format!(
                    "HTTP/1.1 {status_code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (format!("http://{addr}/hook"), rx)
    }

    #[tokio::test]
    async fn send_posts_json_to_local_receiver() {
        let (url, rx) = start_capture_server(200);
        let result = send(&settings_for(url), &sample_project_payload()).await;
        assert!(result.is_ok(), "send failed: {result:?}");

        let request = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("server should receive the webhook POST");
        assert!(request.starts_with("POST /hook"), "request: {request}");
        assert!(
            request.contains(r#""event":"project_finished""#),
            "body missing event: {request}"
        );
        assert!(
            request.contains(r#""projectName":"Alpha""#),
            "body missing projectName: {request}"
        );
    }

    #[tokio::test]
    async fn send_retries_once_on_http_error_then_reports() {
        // Two sequential one-shot servers are needed because send retries.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 8192];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
                    let _ = stream.write_all(
                        b"HTTP/1.1 500 Error\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                }
            }
        });

        let url = format!("http://{addr}/hook");
        let started = std::time::Instant::now();
        let result = send(&settings_for(url), &sample_project_payload()).await;
        assert!(result.is_err(), "500 responses must be reported");
        assert!(started.elapsed() < Duration::from_secs(10));

        // Exactly two attempts (original + one retry) reached the server.
        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(first.starts_with("POST"));
        assert!(second.starts_with("POST"));
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "webhook must not retry more than once"
        );
    }

    #[tokio::test]
    async fn unreachable_url_times_out_without_hanging() {
        // Port 9 (discard) on loopback refuses immediately; use a 1s timeout
        // so even a black-hole endpoint would surface quickly.
        let mut settings = settings_for("http://127.0.0.1:9/hook".to_string());
        settings.timeout_secs = 1;
        let started = std::time::Instant::now();
        let result = send(&settings, &sample_project_payload()).await;
        assert!(result.is_err());
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "unreachable webhook took too long: {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn disabled_webhook_send_is_immediate_ok() {
        let mut settings = settings_for("http://127.0.0.1:9/hook".to_string());
        settings.enabled = false;
        assert!(send(&settings, &sample_project_payload()).await.is_ok());
    }
}
