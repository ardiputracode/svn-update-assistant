# SVN Update Assistant

<p align="center"><img src="assets/logo.png" width="160" alt="SVN Update Assistant logo"></p>

SVN Update Assistant began as a batch script and now also ships as a Windows desktop app. Both update multiple SVN working copies sequentially through TortoiseSVN.

## Overview

SVN Update Assistant is for developers who keep several Subversion projects in separate working copies. Updating them by hand means repeating the same steps for every project: open the folder, right-click, choose **SVN Update**, and wait.

This project provides two ways to automate that workflow:

- **Desktop app** (`svn-update-assistant.exe`) — a native Windows GUI with a project list, per-project enable/disable, live logs, notifications, webhooks, system tray support, and self-update.
- **Batch script** (`update-all-SVN.bat`) — the original lightweight workflow, which updates every first-level working copy beside the script.

The batch script remains the simpler option and needs no installation; the desktop app provides the fuller interface. Both use the TortoiseSVN installation already on the computer and update projects strictly one at a time. Parent-folder scans are not recursive: only direct child folders containing a `.svn` entry become projects. Individual working-copy folders can also be added directly.

## Features

### Desktop app

- Add one or more parent folders, or add individual working-copy folders.
- Discover first-level working copies by their `.svn` entry.
- Enable or disable projects and see per-project status, last run time, and duration.
- Search by project name or path and filter by enabled, disabled, succeeded, or failed status.
- Update all enabled projects, the enabled projects matching the current filters, or a single project.
- Run updates sequentially through `TortoiseProc.exe /command:update /path:"<folder>" /closeonend:1`.
- Stop the current update from the header.
- Stream output to a live log panel with **Copy**, **Export**, **Clear**, and **Stick to bottom**; keep append-only daily log files with configurable retention.
- Send Windows toast notifications for every project, failures only, a run summary, failures plus summary, or never.
- POST optional JSON webhooks for `project_finished` and `run_finished` events.
- Configure the `TortoiseProc.exe` path in Settings.
- Minimize to the system tray, optionally start with Windows or minimized, and hide to the tray on close.
- Optionally run enabled projects 60 seconds after a Windows autostart launch.
- Check GitHub Releases for app updates, verify the download with SHA-256, and install only after user confirmation.
- Install per user without administrator rights, or run as a portable executable.

### Batch script

- Update every first-level folder containing a `.svn` entry beside the script.
- Run updates sequentially with `start /wait`.
- Close TortoiseSVN dialogs automatically only when an update finishes without errors or conflicts (`/closeonend:1`).
- Validate `TortoiseProc.exe` before starting.
- Run from the Windows Startup folder if desired.

## Tech Stack

| Layer | Technology |
|---|---|
| Language | Rust 2021 (minimum Rust 1.88) |
| GUI | Iced 0.14 |
| Async runtime | Tokio |
| HTTP and serialization | reqwest (rustls), serde, serde_json |
| Windows integration | tray-icon, winreg, tauri-winrt-notification |
| Update engine | TortoiseSVN `TortoiseProc.exe` |
| Installer | Inno Setup 6 |
| CI and releases | GitHub Actions (`windows-latest`) |

## Requirements

- Windows. The official installer and release executable target 64-bit Windows.
- [TortoiseSVN](https://tortoisesvn.net/) installed. The desktop app defaults to `C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe` and can use a different path configured in Settings. The batch script uses the same default and must be edited if TortoiseSVN is installed elsewhere.
- Access to the SVN repositories, including a network or VPN connection when required.

To build from source:

- Rust 1.88 or newer with the MSVC toolchain.
- Visual Studio C++ Build Tools with the Windows SDK.
- Inno Setup 6, only when building the installer.

## Installation

### Desktop app (installer)

1. Open [GitHub Releases](https://github.com/ardiputracode/svn-update-assistant/releases).
2. Download `SVN-Update-Assistant-Setup-<version>.exe`.
3. Run the installer. It installs for the current user without an administrator prompt, adds a Start Menu shortcut and an optional desktop shortcut, and registers an uninstaller under **Windows Settings > Apps**.

The current release binaries are not code-signed, so Windows SmartScreen may show a warning. Verify the download's SHA-256 checksum against `SHA256SUMS.txt` from the same release before choosing **More info > Run anyway**.

### Portable executable

Download `svn-update-assistant.exe` from the same release page and run it from any writable folder. No installation is required. Settings and logs are still stored under `%APPDATA%\svn-update-assistant\`.

### Batch script

Download [update-all-SVN.bat](update-all-SVN.bat) and place it in the parent folder that directly contains your SVN working copies. See [Usage](#usage) for the folder layout and how to run it.

### Updating the desktop app

When **Settings > Updates > Automatically check for app updates** is enabled (the default), the app checks GitHub Releases 10 seconds after launch. A newer version is reported in Settings and in a toast. Nothing is installed until you click **Install update**.

The download is verified against `SHA256SUMS.txt` before anything is installed. A copy installed by the Setup program then updates by silently running the new Setup, which replaces the program files, refreshes the uninstaller, and updates the version shown in **Windows Settings > Apps**; a portable copy updates by replacing its own executable. Either way the app relaunches afterwards. Installation is blocked while an SVN update run is active. The batch script is not updated automatically.

### Uninstalling

Use the uninstaller in **Windows Settings > Apps** or the install folder's `unins000.exe`. If the app is running (including minimized to the system tray), the uninstaller stops it first, then removes the program files, shortcuts, and the app's Windows autostart entry. During uninstall you can also tick **Also delete configuration and logs** (unticked by default) to permanently remove `config.json` and the daily logs from AppData; leave it unticked to keep them for a future installation. Silent uninstall always keeps them.

## Usage

### Desktop app

1. Launch **SVN Update Assistant**.
2. Add working copies:
   - **Add Parent Folder** scans the direct children of a folder for `.svn` entries.
   - **Add Folder** adds a single working-copy folder.
   - **Rescan** refreshes the list, and **Remove** removes a parent or single folder from the app.
3. Use the checkbox in each row to enable or disable a project. The setting is saved across restarts.
4. Run updates:
   - **Update All** updates every enabled project.
   - **Update Selected** updates the enabled projects currently shown by the search and status filters.
   - **Update** on a row updates only that project.
   - **Stop** in the header terminates the current update.
5. Monitor the status, last run time, and duration columns. The **Log** panel streams output live; **Copy** copies the current panel text, **Export** saves it to a file, **Clear** clears the panel only, and **Stick to bottom** keeps the newest line visible.
6. Open **Settings** to configure the `TortoiseProc.exe` path, notification mode, webhook, log retention, startup/tray options, and app updates.

A parent folder that is missing or unreadable is shown as an error. A single folder without a `.svn` entry is kept in the list with a visible error instead of becoming a project.

**Update behavior:** the app validates `TortoiseProc.exe` before starting, updates projects one at a time, and passes `/closeonend:1`, so a dialog with errors or conflicts stays open for review. Because TortoiseProc is a GUI application, a clean process exit is recorded as **Succeeded** (inferred); revision-level results are not available.

### Batch script

Place the script in the parent folder of your working copies:

```
D:\All Projects\
├── update-all-SVN.bat
├── Project A\
├── Project B\
├── Project C\
└── ...
```

Double-click `update-all-SVN.bat`. It updates every first-level folder that contains a `.svn` entry, one at a time. If `TortoiseProc.exe` is missing, it shows an error and exits. A TortoiseSVN dialog closes automatically only when the update finishes without errors or conflicts; otherwise it stays open for review.

### Start with Windows

**Desktop app:** open **Settings > Startup and tray** and enable **Start with Windows**. This creates a per-user entry in the Windows Run key (no administrator rights) that launches the app with `--minimized`. Clearing the checkbox removes the entry.

**Batch script:** create a shortcut to `update-all-SVN.bat`, press `Win + R`, run `shell:startup`, and place the shortcut in the Startup folder. The original script stays where it is.

Related desktop options:

- **Start minimized** opens the app hidden in the system tray on a normal launch.
- **Minimize to tray on close** makes the window's X button hide the window instead of exiting. Use the tray menu's **Show** or **Quit** to reopen or exit; a left click or double click on the tray icon also shows the window.
- **Auto-update on startup** updates the enabled projects 60 seconds after a Windows autostart launch only. Manual launches do not trigger it, and quitting before the delay cancels it.

The **Start with Windows** entry stores the path of the executable that was running when the option was enabled. If you move the executable, launch it once from its new location; the app rewrites the entry on the next launch while the option remains enabled.

If the system tray cannot be created, the app logs a warning, never hides the window, and the X button exits normally. Quitting while an update is running cancels the run first and exits after the current update stops.

## Configuration

### TortoiseProc path

Desktop app: open **Settings** and set **TortoiseProc.exe path**, either by typing it or using **Browse**. The page shows whether the file was found.

Batch script: edit the path at the top of `update-all-SVN.bat`:

```bat
set "TORTOISEPROC=C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe"
```

### Settings

| Setting | Default | Notes |
|---|---|---|
| `TortoiseProc.exe` path | `C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe` | Used by the desktop app. |
| Notifications | Failures + summary | Options: Every project, Failures only, Summary only, Failures + summary, Off. |
| Webhook | Disabled | URL and event toggles are configured in Settings. |
| Log retention | 30 days | Older daily log files are deleted automatically. |
| Start with Windows | Off | Per-user Windows Run entry; launches with `--minimized`. |
| Start minimized | Off | Opens hidden in the system tray. |
| Minimize to tray on close | Off | X hides the window; use the tray menu to show or quit. |
| Auto-update on startup | Off | Runs enabled projects 60 seconds after an autostart launch. |
| Automatically check for app updates | On | Checks GitHub Releases 10 seconds after launch. |

### Data files

The app stores its data under `%APPDATA%\svn-update-assistant\`:

| Path | Purpose |
|---|---|
| `config.json` | Parent folders, single folders, per-project enabled flags, TortoiseProc path, notification mode, webhook settings, log retention, startup/tray options, and the app update check preference. |
| `logs\svn-update-assistant-YYYY-MM-DD.log` | Append-only daily logs, pruned after the configured retention period. |

### Webhook payload

When the webhook is enabled, the app POSTs JSON to the configured URL for the events you enable. Requests use a 5-second timeout by default, retry once, and never block or abort an update run.

```json
{
  "event": "project_finished",
  "projectName": "Alpha",
  "projectPath": "D:\\All Projects\\Alpha",
  "status": "succeeded",
  "startedAt": "2026-12-11T10:00:00+07:00",
  "finishedAt": "2026-12-11T10:00:03+07:00",
  "durationMs": 3000,
  "trigger": "toolbar"
}
```

- `event` is `project_finished` or `run_finished`. A run event omits `projectName` and `projectPath` and reports `succeeded`, `failed`, or `cancelled` for the whole run.
- `status` for a project is `succeeded`, `failed`, `cancelled`, or `skipped`.
- `trigger` is `toolbar`, `selected`, `single project`, or `startup`.

The **Test** button in Settings sends a sample request to the configured URL.

## Project Structure

```
.
├── src/
│   ├── main.rs        # Iced app state, update logic, and UI
│   ├── config.rs      # config.json model and persistence
│   ├── scanner.rs     # first-level working-copy discovery
│   ├── runner.rs      # sequential TortoiseProc execution and cancel
│   ├── worker.rs      # runner-to-Iced event bridge
│   ├── log.rs         # log panel buffer and daily log files
│   ├── notify.rs      # Windows toast notifications
│   ├── webhook.rs     # webhook payloads and delivery
│   ├── tray.rs        # system tray icon and menu
│   ├── autostart.rs   # per-user Windows Run entry
│   ├── updater.rs     # GitHub Releases self-update
│   └── icon.rs        # embedded icon decoding
├── installer/         # Inno Setup script and installer build script
├── tests/             # integration tests
├── assets/            # logo and application icons
├── update-all-SVN.bat # batch script (original workflow)
├── build.rs           # Windows icon and version resources
└── Cargo.toml
```

## Development

Clone the repository and run the app from source:

```powershell
git clone https://github.com/ardiputracode/svn-update-assistant.git
cd svn-update-assistant
cargo run
```

Build the release executable:

```powershell
cargo build --release
```

The executable is written to `target\release\svn-update-assistant.exe`.

Run the test suite:

```powershell
cargo test --locked
```

The tests cover configuration, scanning, the sequential runner and cancellation, log retention, webhook delivery, notifications, tray handling, autostart commands, app-update parsing and checksum verification, and app state transitions. They use temporary folders and a compiled stub executable; no real working copy is updated. Two ignored smoke tests are available for manual checks:

```powershell
cargo test send_real_toast_smoke -- --ignored --nocapture
cargo test registry_sync_smoke -- --ignored --nocapture
```

The first shows a real Windows toast. The second writes and removes a test value under the real HKCU Run key.

Build the installer (requires Inno Setup 6):

```powershell
powershell -ExecutionPolicy Bypass -File .\installer\build-installer.ps1
```

The script reads the version from `Cargo.toml`, builds the release executable unless `-SkipCargoBuild` is passed, and writes `dist\SVN-Update-Assistant-Setup-<version>.exe`.

Releases are published by pushing a `v<version>` tag that matches the version in `Cargo.toml`. The [release workflow](.github/workflows/release.yml) runs the tests, builds the executable and installer, generates `SHA256SUMS.txt`, and publishes the GitHub Release.

See [CHANGELOG.md](CHANGELOG.md) for release history.

## Credits

Developed by [Ardi Putra](https://github.com/ardiputracode). The entire codebase was written with AI assistance, designed and directed by its author.

## Disclaimer

SVN Update Assistant is an independent tool and is not affiliated with Apache Subversion or TortoiseSVN. It calls the TortoiseSVN installation already present on the computer.

## License

SVN Update Assistant is licensed under the GNU General Public License v3.0 only (GPL-3.0-only).

Copyright (C) 2026 Ardi Putra

See the [LICENSE](LICENSE) file for the full license text.
