/**
 * Purpose: Checking GitHub Releases for a newer app version and installing
 * it in place (the README roadmap "app self-update" item).
 * Responsibility: Parsing the latest-release payload, comparing semantic
 * versions, selecting the portable exe + checksum assets, downloading with a
 * size cap, verifying SHA-256, replacing the running executable with
 * `self-replace`, and relaunching it.
 * Flow: `main.rs` calls `check_latest` (10 s after launch and from the
 * Settings "Check now" button), then — only after a user click — calls
 * `download_verified` and `apply_update`. The release asset contract is
 * `svn-update-assistant.exe` plus `SHA256SUMS.txt` on the stable
 * `releases/latest` tag `v<version>`. Failures are returned as strings and
 * only logged by the caller.
 */
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Portable executable asset published with every release.
pub const PORTABLE_ASSET_NAME: &str = "svn-update-assistant.exe";

/// Checksum file asset published with every release.
pub const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS.txt";

/// Hard cap for one download (the portable exe is far below this).
pub const MAX_DOWNLOAD_BYTES: u64 = 100 * 1024 * 1024;

/// Hard cap for the (tiny) checksum file.
const MAX_CHECKSUM_BYTES: u64 = 1024 * 1024;

/// One asset of a GitHub release.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
}

/// The subset of the GitHub `releases/latest` payload the updater needs.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

/// A newer release ready to install: its version plus the download URLs of
/// the portable executable and its checksum file.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateInfo {
    pub version: Version,
    pub tag: String,
    pub portable_url: String,
    pub checksums_url: String,
    pub portable_size: Option<u64>,
}

/// The GitHub API URL of the latest stable release of this repository.
pub fn latest_release_url() -> String {
    "https://api.github.com/repos/ardiputracode/svn-update-assistant/releases/latest".to_string()
}

/// Parses a release `tag_name` (`v0.2.0`) into a semantic version.
fn parse_tag(tag: &str) -> Result<Version, String> {
    let stripped = tag.trim().strip_prefix('v').unwrap_or_else(|| tag.trim());
    Version::parse(stripped)
        .map_err(|err| format!("Release tag '{tag}' is not a valid version: {err}"))
}

/// Selects the update to install from a parsed release, if it is newer than
/// `current_version` and carries both required assets.
///
/// # Errors
/// Returns an error when the tag is not a version or a newer release lacks
/// the portable exe or the checksum file.
fn available_update(
    current_version: &str,
    release: &GitHubRelease,
) -> Result<Option<UpdateInfo>, String> {
    let latest = parse_tag(&release.tag_name)?;
    let current = Version::parse(current_version)
        .map_err(|err| format!("Current version '{current_version}' is invalid: {err}"))?;
    if Version::cmp_precedence(&latest, &current) != std::cmp::Ordering::Greater {
        return Ok(None);
    }
    let find = |name: &str| release.assets.iter().find(|asset| asset.name == name);
    let portable = find(PORTABLE_ASSET_NAME).ok_or_else(|| {
        format!(
            "Latest release {} has no {PORTABLE_ASSET_NAME} asset.",
            release.tag_name
        )
    })?;
    let checksums = find(CHECKSUMS_ASSET_NAME).ok_or_else(|| {
        format!(
            "Latest release {} has no {CHECKSUMS_ASSET_NAME} asset.",
            release.tag_name
        )
    })?;
    Ok(Some(UpdateInfo {
        version: latest,
        tag: release.tag_name.clone(),
        portable_url: portable.browser_download_url.clone(),
        checksums_url: checksums.browser_download_url.clone(),
        portable_size: portable.size,
    }))
}

/// Parses one asset's expected SHA-256 from `SHA256SUMS.txt` content.
///
/// Lines use the `sha256sum` format `<hex>  <name>` (a `*` before the name
/// marks binary mode and is ignored). The hex digest is returned lowercase.
pub fn parse_checksum(contents: &str, asset_name: &str) -> Result<String, String> {
    for line in contents.lines() {
        let mut fields = line.split_whitespace();
        let (Some(hash), Some(name)) = (fields.next(), fields.next()) else {
            continue;
        };
        if name.trim_start_matches('*') == asset_name {
            return Ok(hash.to_ascii_lowercase());
        }
    }
    Err(format!(
        "No SHA-256 checksum for {asset_name} in {CHECKSUMS_ASSET_NAME}."
    ))
}

/// Computes the lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Verifies `bytes` against an expected lowercase hex SHA-256 digest.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let actual = sha256_hex(bytes);
    if actual.eq_ignore_ascii_case(expected_hex.trim()) {
        Ok(())
    } else {
        Err(format!(
            "Downloaded file checksum mismatch (expected {expected_hex}, got {actual})."
        ))
    }
}

/// `User-Agent` sent to GitHub.
///
/// The product name cannot be used here: GitHub's edge rejects any
/// User-Agent containing "svn" with HTTP 403 and an HTML error page
/// (verified against api.github.com: `SVN-Updater/0.2.0` is rejected while
/// `UpdateAssistant/0.2.0` is accepted). Keep the "svn" token out of this
/// string, including any URL suffix.
const USER_AGENT: &str = concat!("UpdateAssistant/", env!("CARGO_PKG_VERSION"));

/// Builds the HTTP client shared by the release check and the downloads.
/// GitHub's API requires a `User-Agent` header, so one is always set
/// (see `USER_AGENT`).
fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|err| format!("Cannot build the HTTP client: {err}"))
}

/// Downloads `url` in full, refusing bodies larger than `max_bytes`.
///
/// The cap is enforced both from the `Content-Length` header (when present)
/// and while streaming, so a misbehaving server cannot exhaust memory.
pub async fn download_bounded(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let client = http_client()?;
    download_bounded_with(&client, url, max_bytes).await
}

/// `download_bounded` with a caller-provided client (test seam).
async fn download_bounded_with(
    client: &reqwest::Client,
    url: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|err| format!("Download of {url} failed: {err}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Download of {url} returned HTTP {}.",
            response.status()
        ));
    }
    if response.content_length().is_some_and(|len| len > max_bytes) {
        return Err(format!(
            "Download of {url} exceeds the {max_bytes}-byte limit."
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| format!("Download of {url} failed: {err}"))?
    {
        if bytes.len() as u64 + chunk.len() as u64 > max_bytes {
            return Err(format!(
                "Download of {url} exceeds the {max_bytes}-byte limit."
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Checks the latest GitHub release against the running version.
///
/// Returns `Ok(None)` when the running version is already the latest.
pub async fn check_latest() -> Result<Option<UpdateInfo>, String> {
    check_latest_from(&latest_release_url(), env!("CARGO_PKG_VERSION")).await
}

/// `check_latest` with an explicit feed URL and current version (test seam).
async fn check_latest_from(url: &str, current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let client = http_client()?;
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|err| format!("Update check failed: {err}"))?;
    if !response.status().is_success() {
        // Include a snippet of the response body: GitHub explains rejections
        // there (rate-limit JSON message, abuse-detection pages), and the
        // numeric status alone does not say why the check failed.
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let snippet = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let snippet: String = snippet.chars().take(200).collect();
        return Err(if snippet.is_empty() {
            format!("Update check returned HTTP {status}.")
        } else {
            format!("Update check returned HTTP {status}: {snippet}")
        });
    }
    let release: GitHubRelease = response
        .json()
        .await
        .map_err(|err| format!("Cannot parse the latest release: {err}"))?;
    available_update(current_version, &release)
}

/// Downloads the portable exe and its checksum file, verifies the SHA-256,
/// and writes the verified exe to a temp file ready for `apply_update`.
///
/// # Errors
/// Any download, checksum, or write failure; nothing is installed.
pub async fn download_verified(update: &UpdateInfo) -> Result<PathBuf, String> {
    let checksums = download_bounded(&update.checksums_url, MAX_CHECKSUM_BYTES)
        .await
        .map_err(|err| format!("Checksum download failed: {err}"))?;
    let checksums_text = String::from_utf8_lossy(&checksums);
    let expected = parse_checksum(&checksums_text, PORTABLE_ASSET_NAME)?;
    let bytes = download_bounded(&update.portable_url, MAX_DOWNLOAD_BYTES)
        .await
        .map_err(|err| format!("Update download failed: {err}"))?;
    verify_sha256(&bytes, &expected)?;

    let target = std::env::temp_dir().join(format!(
        "svn-update-assistant-update-{}.exe",
        update.version
    ));
    std::fs::write(&target, &bytes)
        .map_err(|err| format!("Cannot write the downloaded update: {err}"))?;
    Ok(target)
}

/// Arguments for relaunching after a successful self-replacement.
///
/// `--minimized` is passed only for a real autostart launch, so the SVN
/// startup auto-update is not falsely triggered by an update relaunch.
pub fn relaunch_args(autostart_launch: bool) -> Vec<&'static str> {
    if autostart_launch {
        vec!["--minimized"]
    } else {
        Vec::new()
    }
}

/// Replaces the running executable with the verified download at
/// `downloaded`, removes the temp file, and relaunches the new version.
///
/// The caller must exit the current process right after this returns `Ok`
/// (the `self-replace` helper waits for this process to shut down before it
/// deletes the moved-aside old executable on Windows).
///
/// # Errors
/// Returns an error when the replacement or the relaunch fails.
pub fn apply_update(downloaded: &Path, autostart_launch: bool) -> Result<(), String> {
    self_replace::self_replace(downloaded)
        .map_err(|err| format!("Cannot replace the application executable: {err}"))?;
    let _ = std::fs::remove_file(downloaded);

    let exe = std::env::current_exe()
        .map_err(|err| format!("Cannot locate the application executable: {err}"))?;
    std::process::Command::new(exe)
        .args(relaunch_args(autostart_launch))
        .spawn()
        .map_err(|err| format!("Cannot relaunch after the update: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn sample_release(tag: &str) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.to_string(),
            assets: vec![
                ReleaseAsset {
                    name: PORTABLE_ASSET_NAME.to_string(),
                    browser_download_url: "https://example.invalid/svn-update-assistant.exe"
                        .to_string(),
                    size: Some(123_456),
                },
                ReleaseAsset {
                    name: CHECKSUMS_ASSET_NAME.to_string(),
                    browser_download_url: "https://example.invalid/SHA256SUMS.txt".to_string(),
                    size: Some(200),
                },
                ReleaseAsset {
                    name: "SVN-Update-Assistant-Setup-0.2.0.exe".to_string(),
                    browser_download_url: "https://example.invalid/setup.exe".to_string(),
                    size: Some(999),
                },
            ],
        }
    }

    #[test]
    fn newer_release_with_both_assets_is_available() {
        let update = available_update("0.1.0", &sample_release("v0.2.0"))
            .unwrap()
            .expect("0.2.0 must be offered to 0.1.0");
        assert_eq!(update.version, Version::parse("0.2.0").unwrap());
        assert_eq!(update.tag, "v0.2.0");
        assert_eq!(
            update.portable_url,
            "https://example.invalid/svn-update-assistant.exe"
        );
        assert_eq!(
            update.checksums_url,
            "https://example.invalid/SHA256SUMS.txt"
        );
        assert_eq!(update.portable_size, Some(123_456));
    }

    #[test]
    fn same_or_older_release_is_not_offered() {
        assert!(available_update("0.2.0", &sample_release("v0.2.0"))
            .unwrap()
            .is_none());
        assert!(available_update("0.3.0", &sample_release("v0.2.0"))
            .unwrap()
            .is_none());
        // A tag without the `v` prefix parses the same way.
        assert!(available_update("0.2.0", &sample_release("0.2.0"))
            .unwrap()
            .is_none());
    }

    #[test]
    fn newer_release_missing_a_required_asset_is_an_error() {
        let mut no_portable = sample_release("v0.2.0");
        no_portable.assets.retain(|a| a.name != PORTABLE_ASSET_NAME);
        let err = available_update("0.1.0", &no_portable).unwrap_err();
        assert!(err.contains(PORTABLE_ASSET_NAME), "{err}");

        let mut no_checksums = sample_release("v0.2.0");
        no_checksums
            .assets
            .retain(|a| a.name != CHECKSUMS_ASSET_NAME);
        let err = available_update("0.1.0", &no_checksums).unwrap_err();
        assert!(err.contains(CHECKSUMS_ASSET_NAME), "{err}");
    }

    #[test]
    fn invalid_release_tag_is_an_error() {
        let err = available_update("0.1.0", &sample_release("nightly")).unwrap_err();
        assert!(err.contains("not a valid version"), "{err}");
    }

    #[test]
    fn checksum_file_parsing_handles_sha256sum_formats() {
        let contents = "\
ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789  SVN-Update-Assistant-Setup-0.2.0.exe\n\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef *svn-update-assistant.exe\n";
        assert_eq!(
            parse_checksum(contents, PORTABLE_ASSET_NAME).unwrap(),
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        );
        assert!(parse_checksum(contents, "missing.exe").is_err());
        assert!(parse_checksum("", PORTABLE_ASSET_NAME).is_err());
        // Uppercase hex is normalized to lowercase.
        let upper = "AABB  svn-update-assistant.exe\n";
        assert_eq!(parse_checksum(upper, PORTABLE_ASSET_NAME).unwrap(), "aabb");
    }

    #[test]
    fn sha256_matches_the_known_hello_world_vector() {
        let expected = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";
        assert_eq!(sha256_hex(b"hello world"), expected);
        assert!(verify_sha256(b"hello world", expected).is_ok());
        assert!(verify_sha256(b"hello world!", expected).is_err());
        assert!(verify_sha256(b"hello world", &expected.to_uppercase()).is_ok());
    }

    #[test]
    fn relaunch_args_pass_minimized_only_for_autostart_launches() {
        assert_eq!(relaunch_args(true), vec!["--minimized"]);
        assert!(relaunch_args(false).is_empty());
    }

    #[test]
    fn user_agent_has_no_svn_token() {
        // GitHub's edge rejects User-Agents containing "svn" with HTTP 403;
        // the updater User-Agent must stay free of that token.
        assert!(
            !USER_AGENT.to_ascii_lowercase().contains("svn"),
            "{USER_AGENT}"
        );
        assert!(
            USER_AGENT.contains(env!("CARGO_PKG_VERSION")),
            "{USER_AGENT}"
        );
    }

    #[tokio::test]
    async fn check_failure_includes_the_response_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf);
            let body = r#"{"message":"API rate limit exceeded for 127.0.0.1."}"#;
            let response = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
        });
        let base = format!("http://{addr}");
        let err = check_latest_from(&format!("{base}/latest"), "0.1.0")
            .await
            .unwrap_err();
        assert!(err.contains("403"), "{err}");
        assert!(err.contains("rate limit"), "{err}");
    }

    /// Starts a tiny loopback HTTP server that answers from `routes`
    /// (path -> body). Returns the base URL.
    fn start_server(routes: Vec<(String, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..routes.len() {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body = routes
                    .iter()
                    .find(|(route, _)| route == &path)
                    .map(|(_, body)| body.clone())
                    .unwrap_or_else(|| b"not found".to_vec());
                let status = if routes.iter().any(|(route, _)| route == &path) {
                    "200 OK"
                } else {
                    "404 Not Found"
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn bounded_download_returns_body_and_rejects_oversize() {
        let base = start_server(vec![("/app".to_string(), b"hello update".to_vec())]);
        let bytes = download_bounded(&format!("{base}/app"), 1024)
            .await
            .unwrap();
        assert_eq!(bytes, b"hello update");

        let base = start_server(vec![("/big".to_string(), vec![7u8; 2048])]);
        let err = download_bounded(&format!("{base}/big"), 1024)
            .await
            .unwrap_err();
        assert!(err.contains("exceeds"), "{err}");
    }

    #[tokio::test]
    async fn check_and_verified_download_work_over_loopback() {
        let exe_bytes = b"fake portable exe content".to_vec();
        let hash = sha256_hex(&exe_bytes);
        let exe_for_server = exe_bytes.clone();
        let hash_for_server = hash.clone();
        // Bind first so the served release JSON can embed the real base URL.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let server_base = base.clone();
        std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 16384];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (status, body): (&str, Vec<u8>) = if path == "/latest" {
                    let json = format!(
                        r#"{{"tag_name":"v9.9.9","assets":[
                            {{"name":"svn-update-assistant.exe","browser_download_url":"{server_base}/app.exe","size":{}}},
                            {{"name":"SHA256SUMS.txt","browser_download_url":"{server_base}/SHA256SUMS.txt"}}
                        ]}}"#,
                        exe_for_server.len()
                    );
                    ("200 OK", json.into_bytes())
                } else if path == "/SHA256SUMS.txt" {
                    (
                        "200 OK",
                        format!("{hash_for_server}  svn-update-assistant.exe\n").into_bytes(),
                    )
                } else if path == "/app.exe" {
                    ("200 OK", exe_for_server.clone())
                } else {
                    ("404 Not Found", b"not found".to_vec())
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.write_all(&body);
            }
        });

        let update = check_latest_from(&format!("{base}/latest"), "0.1.0")
            .await
            .unwrap()
            .expect("v9.9.9 must be offered over 0.1.0");
        assert_eq!(update.version.to_string(), "9.9.9");

        let downloaded = download_verified(&update).await.unwrap();
        assert_eq!(std::fs::read(&downloaded).unwrap(), exe_bytes);
        let _ = std::fs::remove_file(&downloaded);
    }

    #[tokio::test]
    async fn tampered_download_fails_checksum_verification() {
        let exe_bytes = b"real exe".to_vec();
        let wrong_hash = sha256_hex(b"other exe");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body: Vec<u8> = if path == "/SHA256SUMS.txt" {
                    format!("{wrong_hash}  svn-update-assistant.exe\n").into_bytes()
                } else {
                    exe_bytes.clone()
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        let update = UpdateInfo {
            version: Version::parse("9.9.9").unwrap(),
            tag: "v9.9.9".to_string(),
            portable_url: format!("{base}/app.exe"),
            checksums_url: format!("{base}/SHA256SUMS.txt"),
            portable_size: None,
        };
        let err = download_verified(&update).await.unwrap_err();
        assert!(err.contains("checksum mismatch"), "{err}");
    }
}
