/**
 * Purpose: POSTing JSON events to a user-configured HTTP endpoint.
 * Responsibility: Building the `project_finished` / `run_finished` payloads,
 * formatting them for the configured platform (generic camelCase JSON or a
 * single Discord embed), sending them with reqwest under a timeout with
 * exactly one retry, and honoring the enabled flag plus per-event toggles.
 * Flow: `main.rs` builds payloads from worker events; failures are returned
 * as errors and only logged — a broken webhook must never abort a run.
 */
use crate::config::{WebhookPlatform, WebhookSettings};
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

/// One Discord embed field (`name`/`value` pair shown inside the embed).
#[derive(Debug, Serialize)]
struct DiscordField {
    name: String,
    value: String,
    inline: bool,
}

/// The single embed sent per Discord webhook message.
#[derive(Debug, Serialize)]
struct DiscordEmbed {
    title: String,
    color: u32,
    timestamp: String,
    fields: Vec<DiscordField>,
    footer: DiscordFooter,
}

/// Embed footer text shown at the bottom of the embed.
#[derive(Debug, Serialize)]
struct DiscordFooter {
    text: String,
}

/// Suppresses mention parsing so project names/paths can never ping users.
#[derive(Debug, Serialize)]
struct DiscordAllowedMentions {
    parse: Vec<String>,
}

/// Discord webhook request body: exactly one embed and no mentions.
#[derive(Debug, Serialize)]
struct DiscordWebhookBody {
    embeds: Vec<DiscordEmbed>,
    allowed_mentions: DiscordAllowedMentions,
}

/// Truncates `text` to at most `max_chars` characters (Discord counts
/// characters, not bytes), ending with an ellipsis when shortened.
fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut shortened: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    shortened.push('…');
    shortened
}

/// Formats a millisecond duration for a Discord embed field.
fn format_duration_ms(duration_ms: u64) -> String {
    if duration_ms < 1_000 {
        format!("{duration_ms} ms")
    } else if duration_ms < 60_000 {
        format!("{:.1} s", duration_ms as f64 / 1_000.0)
    } else {
        format!("{}m {}s", duration_ms / 60_000, (duration_ms % 60_000) / 1_000)
    }
}

/// Icon prefix for an embed title, keyed by the payload status string.
fn discord_status_icon(status: &str) -> &'static str {
    match status {
        "succeeded" => "✅",
        "failed" => "❌",
        "cancelled" => "⚠️",
        "skipped" => "⏭️",
        "test" => "🧪",
        _ => "ℹ️",
    }
}

/// Left-border color of the embed as a decimal RGB integer, keyed by status.
fn discord_color(status: &str) -> u32 {
    match status {
        "succeeded" => 0x2ECC71,
        "failed" => 0xE74C3C,
        "cancelled" => 0xF1C40F,
        "test" => 0x3498DB,
        _ => 0x95A5A6,
    }
}

/// Builds the Discord request body for one payload.
///
/// Uses only fields already present on `WebhookPayload` (run payloads carry
/// no per-project counts). Text is truncated to Discord's embed limits —
/// title 256 chars, field values 1024 chars — because Discord rejects
/// over-limit embeds; the fixed field names and short footer keep the total
/// well under the 6000-character embed limit.
fn discord_body(payload: &WebhookPayload) -> DiscordWebhookBody {
    let status = payload.status.as_deref().unwrap_or("unknown");
    let icon = discord_status_icon(status);

    // The settings Test button sends a `run_finished` payload with status
    // `test`; give it its own title instead of "Run finished — test".
    let title = if status == "test" {
        format!("{icon} Test webhook")
    } else if let Some(project_name) = &payload.project_name {
        format!("{icon} {project_name} — {status}")
    } else {
        format!("{icon} Run finished — {status}")
    };

    let mut fields = Vec::new();
    if let Some(project_path) = &payload.project_path {
        fields.push(DiscordField {
            name: "Project path".to_string(),
            value: truncate_chars(project_path, 1_024),
            inline: false,
        });
    }
    fields.push(DiscordField {
        name: "Status".to_string(),
        value: truncate_chars(status, 1_024),
        inline: true,
    });
    fields.push(DiscordField {
        name: "Duration".to_string(),
        value: format_duration_ms(payload.duration_ms),
        inline: true,
    });
    fields.push(DiscordField {
        name: "Trigger".to_string(),
        value: truncate_chars(&payload.trigger, 1_024),
        inline: true,
    });

    DiscordWebhookBody {
        embeds: vec![DiscordEmbed {
            title: truncate_chars(&title, 256),
            color: discord_color(status),
            timestamp: payload.finished_at.clone(),
            fields,
            footer: DiscordFooter {
                text: truncate_chars(
                    &format!("SVN Update Assistant • {}", payload.event),
                    2_048,
                ),
            },
        }],
        allowed_mentions: DiscordAllowedMentions { parse: Vec::new() },
    }
}

/// Sends one payload, retrying exactly once after a short delay.
///
/// The body format follows `settings.platform`: the generic camelCase JSON
/// payload, or one Discord embed. Returns `Ok(())` without sending when the
/// webhook is disabled, the URL is empty, or the event is toggled off.
/// Transport failures and non-2xx responses are returned as errors after the
/// retry; for Discord the raw URL is redacted from error text because the
/// webhook URL contains a secret token.
pub async fn send(settings: &WebhookSettings, payload: &WebhookPayload) -> Result<(), String> {
    if !event_enabled(settings, &payload.event) {
        return Ok(());
    }
    let timeout = Duration::from_secs(settings.timeout_secs.max(1));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|err| format!("Webhook client build failed: {err}"))?;

    // Serialize once: both attempts retry the identical body.
    let request_body = match settings.platform {
        WebhookPlatform::Generic => serde_json::to_value(payload),
        WebhookPlatform::Discord => serde_json::to_value(discord_body(payload)),
    }
    .map_err(|err| format!("Webhook payload serialization failed: {err}"))?;

    let mut last_error = String::new();
    for attempt in 0..=1 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        match client.post(&settings.url).json(&request_body).send().await {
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
    // reqwest error text can embed the request URL; a Discord webhook URL
    // contains a secret token, so never return it in an error string.
    if settings.platform == WebhookPlatform::Discord {
        last_error = last_error.replace(&settings.url, "Discord webhook URL (hidden)");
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
            platform: WebhookPlatform::Generic,
            url,
            events: vec![
                EVENT_PROJECT_FINISHED.to_string(),
                EVENT_RUN_FINISHED.to_string(),
            ],
            timeout_secs: 2,
        }
    }

    fn discord_settings_for(url: String) -> WebhookSettings {
        let mut settings = settings_for(url);
        settings.platform = WebhookPlatform::Discord;
        settings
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

    #[test]
    fn discord_body_formats_project_finished_as_one_embed() {
        let json = serde_json::to_value(discord_body(&sample_project_payload())).unwrap();
        assert_eq!(json["allowed_mentions"]["parse"], serde_json::json!([]));
        let embeds = json["embeds"].as_array().unwrap();
        assert_eq!(embeds.len(), 1);
        let embed = &embeds[0];
        assert_eq!(embed["title"], "✅ Alpha — succeeded");
        assert_eq!(embed["color"], 0x2ECC71);
        assert_eq!(embed["timestamp"], "2026-12-11T10:00:03+07:00");
        let fields = embed["fields"].as_array().unwrap();
        let field = |name: &str| {
            fields
                .iter()
                .find(|f| f["name"] == name)
                .unwrap_or_else(|| panic!("missing field {name}: {fields:?}"))
        };
        assert_eq!(field("Project path")["value"], r"D:\All Projects\Alpha");
        assert_eq!(field("Status")["value"], "succeeded");
        assert_eq!(field("Duration")["value"], "3.0 s");
        assert_eq!(field("Trigger")["value"], "toolbar");
    }

    #[test]
    fn discord_body_formats_run_finished_without_project_fields() {
        let payload = WebhookPayload::run_finished(
            &RunSummary::default(),
            false,
            "2026-12-11T10:00:00+07:00".to_string(),
            "2026-12-11T10:01:00+07:00".to_string(),
            60_000,
            "toolbar",
        );
        let json = serde_json::to_value(discord_body(&payload)).unwrap();
        let embed = &json["embeds"][0];
        assert_eq!(embed["title"], "✅ Run finished — succeeded");
        assert_eq!(embed["fields"][0]["name"], "Status");
        assert_eq!(embed["fields"][1]["value"], "1m 0s");
    }

    #[test]
    fn discord_body_test_payload_gets_test_title_and_color() {
        let json = serde_json::to_value(discord_body(&WebhookPayload::test("settings-test"))).unwrap();
        let embed = &json["embeds"][0];
        assert_eq!(embed["title"], "🧪 Test webhook");
        assert_eq!(embed["color"], 0x3498DB);
    }

    #[test]
    fn discord_body_truncates_text_to_embed_limits() {
        // Discord rejects over-limit titles (256) and field values (1024).
        let payload = WebhookPayload::project_finished(
            &"A".repeat(300),
            &"P".repeat(2_000),
            ProjectStatus::Succeeded,
            "2026-12-11T10:00:00+07:00".to_string(),
            "2026-12-11T10:00:03+07:00".to_string(),
            3_000,
            "toolbar",
        );
        let json = serde_json::to_value(discord_body(&payload)).unwrap();
        let embed = &json["embeds"][0];
        assert!(embed["title"].as_str().unwrap().chars().count() <= 256);
        assert!(embed["title"].as_str().unwrap().ends_with('…'));
        let path_value = embed["fields"][0]["value"].as_str().unwrap();
        assert!(path_value.chars().count() <= 1_024);
        assert!(path_value.ends_with('…'));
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
    async fn send_posts_discord_embed_to_local_receiver() {
        let (url, rx) = start_capture_server(200);
        let result = send(
            &discord_settings_for(url),
            &sample_project_payload(),
        )
        .await;
        assert!(result.is_ok(), "send failed: {result:?}");

        let request = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("server should receive the Discord webhook POST");
        assert!(request.starts_with("POST /hook"), "request: {request}");
        assert!(request.contains(r#""embeds""#), "body missing embeds: {request}");
        assert!(
            request.contains("\"title\":\"✅ Alpha — succeeded\""),
            "body missing embed title: {request}"
        );
        assert!(
            request.contains(r#""parse":[]"#),
            "body must suppress mentions: {request}"
        );
        assert!(
            !request.contains("projectName"),
            "Discord body must not carry generic fields: {request}"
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
