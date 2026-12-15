# One-click installer, custom branding, and app auto-update
Status: approved

## Goal and done-criteria
- Ship v0.2.0 as `SVN-Update-Assistant-Setup-0.2.0.exe`: per-user install, no UAC, Start Menu shortcut, optional desktop shortcut, uninstall entry, and the custom app icon.
- Add in-app self-update (the README roadmap item, not scheduled SVN updates): background check of GitHub Releases, user-confirmed install, SHA-256 verification, and no install while an SVN update is running.
- Show the custom logo in Explorer/exe, title bar, taskbar, tray, Setup, and the uninstaller; exe Properties shows product name, version, and copyright.
- Publishing tag `v0.2.0` builds and uploads the Setup, portable exe, and checksums through GitHub Actions.
- `cargo test` and `cargo build --release` pass; installed and portable update flows are manually verified.

## Locked decisions
- First release: `v0.2.0` (`Cargo.toml` bumped from 0.1.0).
- Auto-check runs after every launch, including autostart launches, 10 seconds after start. It is optional, not mandatory: `auto_check_updates` is user-toggleable (default on), check failures are log-only, and installation always requires a user click.
- Installer scope: per-user, no admin prompt.
- Update feed: public GitHub Releases, stable `releases/latest`.

## Out of scope
Code signing, delta updates, beta channel, rollback UI, all-users install, single-instance guard, scheduled SVN updates, branded toast AUMID/icon, non-Windows packaging.

## Chosen design
- Installer: Inno Setup 6, `PrivilegesRequired=lowest`, `DefaultDirName={autopf}\SVN Update Assistant` (per-user), reduced wizard, `SetupIconFile=assets\app.ico`, `UninstallDisplayIcon` = the exe. Uninstall removes the app's HKCU Run value; `config.json` and logs stay.
- Updater: `src/updater.rs` calls GitHub `releases/latest`, requires the portable asset `svn-update-assistant.exe` and `SHA256SUMS.txt`, downloads with a size cap, verifies SHA-256, applies with `self-replace`, relaunches, then exits the old process. Works for installed and portable copies in writable folders.
- UX: Settings gets an "Updates" section (current version, auto-check toggle, "Check now", status, "Install update"). A found update is logged and toasted; install is disabled while `is_running` or quitting. Relaunch passes `--minimized` only for a real autostart launch, so the SVN startup auto-update is not falsely triggered.
- Branding: `assets/logo.png`, multi-size `assets/app.ico`, derived 32x32 `assets/icon.ico`. `build.rs` + `winresource` embeds icon and version info. A new framework-independent `src/icon.rs` decodes the ICO for the tray and the window.
- Release: `.github/workflows/release.yml` on `v*` tags: tag/version match, `cargo test --locked`, `cargo build --release`, Inno build, SHA-256 file, `gh release create`.

## Alternatives considered
- Installer-based update (download and run Setup silently): keeps Apps & Features accurate but needs exit orchestration and risks installing a second copy for portable users.
- `self_update` crate: larger dependency and requires a zip release asset; `self-replace` plus the existing `reqwest` is smaller.
- WiX/MSI: heavier and admin/UAC oriented.
- Portable-only releases: does not meet the one-click installer requirement.

## Interfaces and data changes
- `AppConfig.auto_check_updates: bool` with serde default true; legacy `config.json` files load unchanged. Separate from `auto_update_on_startup` (SVN projects).
- Release asset contract: `svn-update-assistant.exe`, `SHA256SUMS.txt`, `SVN-Update-Assistant-Setup-<version>.exe`; tag is `v<Cargo.toml version>`.
- New runtime deps: `self-replace`, `sha2`, `semver` (already in the lock graph). New build dep: `winresource`.
- Installer identity: one fixed Inno `AppId` GUID, per-user uninstall key, and the app-owned `HKCU\...\Run` value `SVN Update Assistant`.
- No changes to scanner/runner SVN semantics or the batch fallback contract.

## Tasks
- [x] 1. Branding and exe resources - files: `assets/logo.png`, `assets/app.ico`, `assets/icon.ico`, `build.rs`, `src/icon.rs`, `src/tray.rs`, `src/main.rs`, `Cargo.toml` - verify: ICO frame inspection, `cargo test` icon tests, `cargo build --release`, PowerShell `VersionInfo`/`ExtractAssociatedIcon`, visual window/tray check. Derive a 32-bpp 32x32 tray frame if the supplied ICO lacks one. (Done: derived 32x32 BMP `icon.ico` from `app.ico`; exe `VersionInfo` and associated icon verified; window screenshot verified.)
- [x] 2. Updater core - files: `src/updater.rs`, `Cargo.toml`, `Cargo.lock` - implement release parsing, semver comparison, asset selection, bounded download, checksum verification, self-replace, and relaunch. Verify: `cargo test` for parsing/version/checksum/loopback download; apply path is manual-only. (Done; tamper checksum verified over loopback.)
- [x] 3. Config and App/UI wiring - files: `src/config.rs`, `src/main.rs`, `docs/ui/APP-MAP.md` - add `auto_check_updates`, the 10 s one-shot check on every launch, Messages/Task state, toast/log, Updates section, install guard, and relaunch mode. Verify: config legacy test, App state tests, `cargo run` visual check. Read `docs/ui/APP-MAP.md` before UI edits; `DESIGN-SPEC.md` is absent as expected; update APP-MAP section 11. (Done; release exe launched and window captured, Settings page live click not captured due to DPI coordinates — covered by App view tests.)
- [ ] 4. Inno installer - files: `installer/svn-update-assistant.iss`, `installer/build-installer.ps1` - per-user paths, reduced wizard, shortcuts, uninstaller, Run-value cleanup, icon/version. Verify: `iscc` build, clean-profile install/uninstall, no UAC, shortcuts/icon/version, autostart value removed, config/logs preserved. Local Inno Setup installation needs approval; CI installs it. (Scripts written and build script verified to parse and report the missing local Inno; `iscc` build/install remains pending CI or an approved local Inno install.)
- [ ] 5. Release workflow - files: `.github/workflows/release.yml`, `installer/build-installer.ps1` - tag/version check, tests, build, installer, checksums, GitHub Release. Verify: workflow review and a test `v0.2.0` tag push (approval needed); inspect published assets and install from the release. (Workflow written; tag/version and checksum PowerShell logic verified locally. No tag was pushed and no release published in this session.)
- [x] 6. Documentation - files: `README.md`, `CHANGELOG.md`, `docs/SVN-Update-Assistant.md`, `docs/ui/APP-MAP.md` - installation/update/uninstall/portable sections, logo, version, roadmap checkboxes; verify links and commands. (Done.)
- [ ] 7. End-to-end QA - install v0.1.0/previous build, publish v0.2.0, then check/download/install/relaunch from installed and portable copies; tamper checksum test; install blocked during a run; autostart path preserved; tray/window/exe/installer icons; uninstall keeps user data. Report anything not actually run. (Partially: tamper-checksum and install-blocked covered by automated tests; window/exe icons verified. Published-release install/relaunch from installed and portable copies, installer install/uninstall, and autostart-path preservation after a real update were NOT run.)

## Risks and open questions
1. Unsigned binaries may trigger SmartScreen/AV warnings; checksums help integrity, not authenticity. Authenticode is deferred unless a certificate is provided.
2. Self-replace needs a writable exe path; protected folders fail. No single-instance guard means two instances could race during update.
3. No rollback: `releases/latest` reaches everyone immediately. Mitigate with tests, checksums, and a manual smoke pass; a staged channel is future work.
4. Apps & Features keeps the initial install version after an in-app update (cosmetic) unless registry `DisplayVersion` syncing is added later. (Fixed in 0.4.0: installer-managed copies now update through the verified Setup asset silently — refreshing the uninstall entry and uninstaller — with a startup `DisplayVersion` heal for copies updated before the fix; portable copies still self-replace.)
5. Logo compatibility: tray decoding expects a 32-bpp frame; the 32x32 asset is derived and verified during task 1.
- Open: code signing now or later; confirm the current `assets/icon.ico` placeholder is fully replaced by the new logo.
