/**
 * Purpose: Checking GitHub Releases for a newer app version and installing
 * it in place (the README roadmap "app self-update" item).
 * Responsibility: Parsing the latest-release payload, comparing semantic
 * versions, selecting the portable exe, Setup installer, and checksum
 * assets, downloading with a size cap, verifying SHA-256, and installing.
 * Installer-managed copies (an Inno `unins*.exe` next to the running exe)
 * update by silently running the verified Setup asset so the uninstall
 * registry entry and uninstaller are refreshed with the new version;
 * portable copies self-replace the running executable. Both paths relaunch
 * the app afterwards.
 * Flow: `main.rs` calls `check_latest` (10 s after launch and from the
 * Settings "Check now" button), then — only after a user click — calls
 * `download_verified` and `apply_update`. The release asset contract is
 * `svn-update-assistant.exe`, `SVN-Update-Assistant-Setup-<version>.exe`,
 * and `SHA256SUMS.txt` on the stable `releases/latest` tag `v<version>`.
 * `sync_display_version` additionally heals the Windows install version at
 * boot. Failures are returned as strings and only logged by the caller.
 */
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Portable executable asset published with every release.
pub const PORTABLE_ASSET_NAME: &str = "svn-update-assistant.exe";

/// Prefix of the Inno Setup installer asset (`<prefix><version>.exe`)
/// published with every release.
pub const SETUP_ASSET_PREFIX: &str = "SVN-Update-Assistant-Setup-";

/// Checksum file asset published with every release.
pub const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS.txt";

/// File-name prefix of the uninstaller Inno Setup writes next to the
/// installed exe (`unins000.exe` for the first install).
const UNINSTALLER_PREFIX: &str = "unins";

/// The Setup installer asset name for `version`
/// (`SVN-Update-Assistant-Setup-<version>.exe`).
pub fn setup_asset_name(version: &Version) -> String {
    format!("{SETUP_ASSET_PREFIX}{version}.exe")
}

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
/// the portable executable and its checksum file. The Setup installer asset
/// is optional: releases without it (and portable copies in general) fall
/// back to the portable self-replace path.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateInfo {
    pub version: Version,
    pub tag: String,
    pub portable_url: String,
    pub checksums_url: String,
    pub portable_size: Option<u64>,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub installer_size: Option<u64>,
}

/// A verified download ready for `apply_update`.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadedUpdate {
    /// Temp file holding the verified portable exe or Setup installer.
    pub path: PathBuf,
    /// True when `path` is the Setup installer (installer-managed copy),
    /// false when it is the portable exe.
    pub via_installer: bool,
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
    // The Setup asset is matched by its exact release-contract name. It is
    // optional: a release without it still updates portable copies (and
    // installer-managed copies fall back to self-replace).
    let setup_name = setup_asset_name(&latest);
    let installer = find(&setup_name);
    Ok(Some(UpdateInfo {
        version: latest,
        tag: release.tag_name.clone(),
        portable_url: portable.browser_download_url.clone(),
        checksums_url: checksums.browser_download_url.clone(),
        portable_size: portable.size,
        installer_url: installer.map(|asset| asset.browser_download_url.clone()),
        installer_name: installer.map(|_| setup_name),
        installer_size: installer.and_then(|asset| asset.size),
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

/// Whether `exe` is the copy Inno Setup installed: Setup writes its
/// uninstaller (`unins000.exe`) next to the exe and registers the uninstall
/// entry, while a portable copy has no such sibling. Only installer-managed
/// copies may update through the Setup asset, so a portable copy is never
/// silently turned into an installed one (or duplicated).
pub fn is_installer_managed(exe: &Path) -> bool {
    exe.parent().is_some_and(has_uninstaller_sibling)
}

/// Whether `dir` directly contains an Inno uninstaller executable.
fn has_uninstaller_sibling(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.starts_with(UNINSTALLER_PREFIX) && name.ends_with(".exe")
    })
}

/// Downloads the update asset and its checksum file, verifies the SHA-256,
/// and writes the verified file to a temp path ready for `apply_update`.
///
/// Installer-managed copies download the Setup installer (when the release
/// carries one) so `apply_update` can refresh the uninstall registry entry
/// and uninstaller; every other copy downloads the portable exe.
///
/// # Errors
/// Any download, checksum, or write failure; nothing is installed.
pub async fn download_verified(update: &UpdateInfo) -> Result<DownloadedUpdate, String> {
    let use_installer = update.installer_url.is_some()
        && std::env::current_exe().is_ok_and(|exe| is_installer_managed(&exe));
    download_verified_with(update, use_installer).await
}

/// `download_verified` with an explicit installer choice (test seam).
/// The installer is used only when `use_installer` is set and the release
/// carries the Setup asset; otherwise the portable exe is downloaded.
async fn download_verified_with(
    update: &UpdateInfo,
    use_installer: bool,
) -> Result<DownloadedUpdate, String> {
    let (url, asset_name, via_installer) =
        match (use_installer, &update.installer_url, &update.installer_name) {
            (true, Some(url), Some(name)) => (url.clone(), name.clone(), true),
            _ => (
                update.portable_url.clone(),
                PORTABLE_ASSET_NAME.to_string(),
                false,
            ),
        };

    let checksums = download_bounded(&update.checksums_url, MAX_CHECKSUM_BYTES)
        .await
        .map_err(|err| format!("Checksum download failed: {err}"))?;
    let checksums_text = String::from_utf8_lossy(&checksums);
    let expected = parse_checksum(&checksums_text, &asset_name)?;
    let bytes = download_bounded(&url, MAX_DOWNLOAD_BYTES)
        .await
        .map_err(|err| format!("Update download failed: {err}"))?;
    verify_sha256(&bytes, &expected)?;

    // Keep the Setup asset's own name (it carries the version). The portable
    // download gets a unique temp name so parallel downloads (two running
    // instances) cannot clobber or delete each other's file.
    let file_name = if via_installer {
        asset_name
    } else {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        format!("svn-update-assistant-update-{}-{nonce}.exe", update.version)
    };
    let target = std::env::temp_dir().join(file_name);
    std::fs::write(&target, &bytes)
        .map_err(|err| format!("Cannot write the downloaded update: {err}"))?;
    Ok(DownloadedUpdate {
        path: target,
        via_installer,
    })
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

/// Arguments for silently running the verified Setup installer.
///
/// The click on "Install update" is the user's confirmation, so no wizard
/// is shown. Relaunching after the silent install is not a Setup command
/// line parameter (Inno Setup offers no way to read one back); instead
/// `apply_update` leaves a relaunch marker in the registry that the
/// post-install step in `installer/svn-update-assistant.iss` consumes.
pub fn installer_args() -> Vec<&'static str> {
    vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]
}

/// Registry key holding the relaunch marker for a silent Setup update.
/// Setup reads and deletes the value in `InitializeSetup`, then relaunches
/// the app with it after installing; a manual Setup run finds no marker.
pub const RELAUNCH_MARKER_KEY_PATH: &str = r"Software\SVN Update Assistant\Update";

/// Registry value holding the relaunch arguments (`""` or `"--minimized"`).
pub const RELAUNCH_MARKER_VALUE_NAME: &str = "RelaunchAfterUpdate";

/// Relaunch arguments stored in the marker: `--minimized` only for a real
/// autostart launch, exactly like `relaunch_args`.
pub fn relaunch_marker_value(autostart_launch: bool) -> &'static str {
    if autostart_launch {
        "--minimized"
    } else {
        ""
    }
}

/// Writes the relaunch marker consumed by the Setup post-install step.
///
/// # Errors
/// Registry failures are returned as strings for the log; no installer is
/// started without a marker, because the app would stay closed.
#[cfg(windows)]
fn write_relaunch_marker(autostart_launch: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey_with_flags(RELAUNCH_MARKER_KEY_PATH, KEY_WRITE)
        .map_err(|err| format!("Cannot open the update marker registry key: {err}"))?;
    key.set_value(
        RELAUNCH_MARKER_VALUE_NAME,
        &relaunch_marker_value(autostart_launch),
    )
    .map_err(|err| format!("Cannot write the update relaunch marker: {err}"))
}

/// Installer updates are a Windows-only path (Inno Setup).
#[cfg(not(windows))]
fn write_relaunch_marker(_autostart_launch: bool) -> Result<(), String> {
    Err("Installer updates are only available on Windows.".to_string())
}

/// Best-effort removal of the relaunch marker (used when the installer
/// cannot be started, so a later manual Setup run does not relaunch).
#[cfg(windows)]
fn clear_relaunch_marker() {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(RELAUNCH_MARKER_KEY_PATH, KEY_WRITE) {
        let _ = key.delete_value(RELAUNCH_MARKER_VALUE_NAME);
    }
}

/// Installer updates are a Windows-only path (Inno Setup).
#[cfg(not(windows))]
fn clear_relaunch_marker() {}

/// Installs a verified download from `download_verified`.
///
/// Installer-managed copies (`via_installer`): leave the relaunch marker
/// (see `installer_args`), start the Setup installer silently, and let it
/// replace the files, refresh the uninstall registry entry and
/// uninstaller, consume the marker, and relaunch the app. The temp
/// installer is left in place because it is running.
///
/// Portable copies: replace the running executable with `self-replace`,
/// remove the temp file, and relaunch the new version.
///
/// The caller must exit the current process right after this returns `Ok`
/// (the `self-replace` helper waits for this process to shut down before it
/// deletes the moved-aside old executable on Windows, and Setup's
/// `CloseApplications` handling closes this process before replacing it).
///
/// # Errors
/// Returns an error when the replacement/installer start or the relaunch
/// fails.
pub fn apply_update(downloaded: &DownloadedUpdate, autostart_launch: bool) -> Result<(), String> {
    if downloaded.via_installer {
        // The marker must exist before Setup starts; it is consumed by
        // Setup's InitializeSetup, so a failed spawn clears it again.
        write_relaunch_marker(autostart_launch)?;
        if let Err(err) = std::process::Command::new(&downloaded.path)
            .args(installer_args())
            .spawn()
        {
            clear_relaunch_marker();
            return Err(format!("Cannot start the update installer: {err}"));
        }
        return Ok(());
    }

    self_replace::self_replace(&downloaded.path)
        .map_err(|err| format!("Cannot replace the application executable: {err}"))?;
    let _ = std::fs::remove_file(&downloaded.path);

    let exe = std::env::current_exe()
        .map_err(|err| format!("Cannot locate the application executable: {err}"))?;
    std::process::Command::new(exe)
        .args(relaunch_args(autostart_launch))
        .spawn()
        .map_err(|err| format!("Cannot relaunch after the update: {err}"))?;
    Ok(())
}

/// Per-user uninstall key Inno Setup writes for this app: the fixed `AppId`
/// from `installer/svn-update-assistant.iss` plus Inno's `_is1` suffix.
/// Windows Settings > Apps reads `DisplayVersion` from this key, so it must
/// stay in sync with the `.iss` AppId.
pub const UNINSTALL_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{9549E34C-DA0F-43DD-90FF-163356B7397B}_is1";

/// Registry value holding the version shown in Windows Settings > Apps.
pub const DISPLAY_VERSION_VALUE: &str = "DisplayVersion";

/// Whether the registered `DisplayVersion` must be rewritten to `current`.
/// A missing value inside our (GUID-keyed) uninstall entry also needs one.
pub fn display_version_needs_update(registered: Option<&str>, current: &str) -> bool {
    registered.is_none_or(|value| value.trim() != current.trim())
}

/// Rewrites the uninstall entry's `DisplayVersion` to the running version
/// and returns `Ok(true)` when it changed.
///
/// This heals copies updated before installer-managed updates existed: they
/// self-replaced the exe while this registry value (and the uninstaller)
/// stayed at the install-time version. Only an installer-managed copy (see
/// `is_installer_managed`) is healed — a portable copy has no uninstall
/// entry, and a moved installed exe must not rewrite the version of the
/// copy still sitting in the install folder. Newer installer-managed
/// updates refresh the whole entry (and the uninstaller) through Setup, so
/// after an update this normally finds the value already current.
///
/// # Errors
/// Registry failures are returned as strings for the log; no entry (a
/// portable copy) is `Ok(false)`, not an error.
pub fn sync_display_version() -> Result<bool, String> {
    let exe = std::env::current_exe()
        .map_err(|err| format!("Cannot locate the application executable: {err}"))?;
    if !is_installer_managed(&exe) {
        return Ok(false);
    }
    write_display_version(
        UNINSTALL_KEY_PATH,
        DISPLAY_VERSION_VALUE,
        env!("CARGO_PKG_VERSION"),
    )
}

/// Writes `version` as the `DisplayVersion` under `key_path` when it
/// differs, returning whether it changed. A missing key (not installed via
/// Setup) is `Ok(false)`.
#[cfg(windows)]
fn write_display_version(key_path: &str, value_name: &str, version: &str) -> Result<bool, String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = match hkcu.open_subkey_with_flags(key_path, KEY_READ | KEY_WRITE) {
        Ok(key) => key,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => {
            return Err(format!(
                "Cannot open the Windows uninstall registry key: {err}"
            ))
        }
    };
    let registered: Option<String> = match key.get_value(value_name) {
        Ok(value) => Some(value),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(format!("Cannot read the Windows install version: {err}")),
    };
    if !display_version_needs_update(registered.as_deref(), version) {
        return Ok(false);
    }
    key.set_value(value_name, &version)
        .map_err(|err| format!("Cannot write the Windows install version: {err}"))?;
    Ok(true)
}

/// Windows-only registry update; elsewhere there is no uninstall entry.
#[cfg(not(windows))]
fn write_display_version(
    _key_path: &str,
    _value_name: &str,
    _version: &str,
) -> Result<bool, String> {
    Ok(false)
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
        // The sample release carries the Setup asset for its own version.
        assert_eq!(
            update.installer_name.as_deref(),
            Some("SVN-Update-Assistant-Setup-0.2.0.exe")
        );
        assert_eq!(
            update.installer_url.as_deref(),
            Some("https://example.invalid/setup.exe")
        );
        assert_eq!(update.installer_size, Some(999));
    }

    #[test]
    fn release_without_setup_asset_falls_back_to_portable() {
        let mut release = sample_release("v0.2.0");
        release
            .assets
            .retain(|asset| !asset.name.starts_with(SETUP_ASSET_PREFIX));
        let update = available_update("0.1.0", &release)
            .unwrap()
            .expect("portable update must still be offered without a Setup asset");
        assert!(update.installer_url.is_none());
        assert!(update.installer_name.is_none());
        assert!(update.installer_size.is_none());
    }

    #[test]
    fn setup_asset_name_uses_the_release_contract() {
        assert_eq!(
            setup_asset_name(&Version::parse("0.3.0").unwrap()),
            "SVN-Update-Assistant-Setup-0.3.0.exe"
        );
    }

    #[test]
    fn installer_args_run_silently_without_a_wizard() {
        assert_eq!(
            installer_args(),
            vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]
        );
    }

    #[test]
    fn relaunch_marker_passes_minimized_only_for_autostart_launches() {
        assert_eq!(relaunch_marker_value(true), "--minimized");
        assert_eq!(relaunch_marker_value(false), "");
    }

    #[test]
    fn display_version_sync_only_rewrites_a_stale_value() {
        assert!(display_version_needs_update(None, "0.3.0"));
        assert!(display_version_needs_update(Some("0.2.0"), "0.3.0"));
        assert!(!display_version_needs_update(Some("0.3.0"), "0.3.0"));
        assert!(!display_version_needs_update(Some(" 0.3.0 "), "0.3.0"));
    }

    #[test]
    fn installer_managed_detection_uses_the_uninstaller_sibling() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(PORTABLE_ASSET_NAME);
        assert!(
            !is_installer_managed(&exe),
            "portable copy has no uninstaller"
        );

        std::fs::write(dir.path().join("unins000.exe"), b"fake").unwrap();
        assert!(
            is_installer_managed(&exe),
            "Inno writes unins000.exe next to the installed exe"
        );

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("UNINS001.EXE"), b"fake").unwrap();
        assert!(is_installer_managed(&dir.path().join(PORTABLE_ASSET_NAME)));

        // Unrelated files must not mark a portable copy as installed.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("unins-notes.txt"), b"fake").unwrap();
        assert!(!is_installer_managed(&dir.path().join(PORTABLE_ASSET_NAME)));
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
        assert!(!downloaded.via_installer);
        assert_eq!(std::fs::read(&downloaded.path).unwrap(), exe_bytes);
        let _ = std::fs::remove_file(&downloaded.path);
    }

    #[tokio::test]
    async fn installer_download_is_verified_against_the_setup_checksum() {
        let setup_bytes = b"fake setup installer content".to_vec();
        let setup_hash = sha256_hex(&setup_bytes);
        let setup_for_server = setup_bytes.clone();
        let hash_for_server = setup_hash.clone();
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
                            {{"name":"svn-update-assistant.exe","browser_download_url":"{server_base}/app.exe"}},
                            {{"name":"SVN-Update-Assistant-Setup-9.9.9.exe","browser_download_url":"{server_base}/setup.exe","size":{}}},
                            {{"name":"SHA256SUMS.txt","browser_download_url":"{server_base}/SHA256SUMS.txt"}}
                        ]}}"#,
                        setup_for_server.len()
                    );
                    ("200 OK", json.into_bytes())
                } else if path == "/SHA256SUMS.txt" {
                    (
                        "200 OK",
                        format!("{hash_for_server}  SVN-Update-Assistant-Setup-9.9.9.exe\n")
                            .into_bytes(),
                    )
                } else if path == "/setup.exe" {
                    ("200 OK", setup_for_server.clone())
                } else {
                    ("404 Not Found", b"not found".to_vec())
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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
        assert_eq!(
            update.installer_name.as_deref(),
            Some("SVN-Update-Assistant-Setup-9.9.9.exe")
        );

        // Installer-managed copy: download the Setup asset, checked against
        // the Setup line of SHA256SUMS.txt (not the portable line).
        let downloaded = download_verified_with(&update, true).await.unwrap();
        assert!(downloaded.via_installer);
        assert_eq!(
            downloaded.path.file_name().unwrap(),
            "SVN-Update-Assistant-Setup-9.9.9.exe"
        );
        assert_eq!(std::fs::read(&downloaded.path).unwrap(), setup_bytes);
        let _ = std::fs::remove_file(&downloaded.path);
    }

    #[tokio::test]
    async fn installer_choice_without_setup_asset_downloads_the_portable_exe() {
        let exe_bytes = b"fake portable exe content".to_vec();
        let hash = sha256_hex(&exe_bytes);
        let base = start_server(vec![
            (
                "/SHA256SUMS.txt".to_string(),
                format!("{hash}  svn-update-assistant.exe\n").into_bytes(),
            ),
            ("/app.exe".to_string(), exe_bytes.clone()),
        ]);
        let update = UpdateInfo {
            version: Version::parse("9.9.9").unwrap(),
            tag: "v9.9.9".to_string(),
            portable_url: format!("{base}/app.exe"),
            checksums_url: format!("{base}/SHA256SUMS.txt"),
            portable_size: None,
            installer_url: None,
            installer_name: None,
            installer_size: None,
        };

        // Even when an installer update is requested, a release without the
        // Setup asset falls back to the verified portable exe.
        let downloaded = download_verified_with(&update, true).await.unwrap();
        assert!(!downloaded.via_installer);
        assert_eq!(std::fs::read(&downloaded.path).unwrap(), exe_bytes);
        let _ = std::fs::remove_file(&downloaded.path);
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
            installer_url: None,
            installer_name: None,
            installer_size: None,
        };
        let err = download_verified(&update).await.unwrap_err();
        assert!(err.contains("checksum mismatch"), "{err}");
    }

    /// Manual registry smoke test. Writes and rewrites a test-only value
    /// under a test-only uninstall subkey in HKCU; the real app uninstall
    /// entry is never touched.
    #[cfg(windows)]
    #[test]
    #[ignore = "writes to the real HKCU registry (test subkey only)"]
    fn registry_display_version_smoke() {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
        use winreg::RegKey;

        const TEST_KEY: &str =
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SVN Update Assistant (test)";
        const TEST_VALUE: &str = "DisplayVersion (test)";

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        // Start clean in case a previous manual run panicked mid-test.
        let _ = hkcu.delete_subkey_all(TEST_KEY);
        hkcu.create_subkey(TEST_KEY).unwrap();

        // A missing value inside the entry is written once...
        assert!(write_display_version(TEST_KEY, TEST_VALUE, "0.2.0").unwrap());
        // ...and rewriting the same version is a no-op.
        assert!(!write_display_version(TEST_KEY, TEST_VALUE, "0.2.0").unwrap());

        // A stale recorded version (the self-replaced-copy case) is corrected.
        assert!(write_display_version(TEST_KEY, TEST_VALUE, "0.3.0").unwrap());
        let key = hkcu.open_subkey_with_flags(TEST_KEY, KEY_READ).unwrap();
        assert_eq!(key.get_value::<String, _>(TEST_VALUE).unwrap(), "0.3.0");

        hkcu.delete_subkey_all(TEST_KEY).unwrap();
    }
}
