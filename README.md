# SVN Update Assistant

<p align="center"><img src="assets/logo.png" width="160" alt="SVN Update Assistant logo"></p>

> **Simplify and Automate SVN Updates.**

Update all your SVN working copies with a single double-click. SVN Update Assistant walks through every project folder in a parent directory and runs a TortoiseSVN update on each one, so you no longer have to open, right-click, and wait for every project by hand.

---

## Features

- **One-click update:** updates every SVN working copy in the folder where the script lives
- **Sequential and safe:** waits for each update to finish before starting the next one
- **Visible errors:** the TortoiseSVN dialog stays open when an update has errors or conflicts
- **No extra software:** uses your existing TortoiseSVN installation
- **Optional auto-start:** can run automatically every time you log in to Windows
- **System tray residency (desktop app):** keep the app running in the tray, reopen it from the tray icon, and quit explicitly
- **Startup auto-update (desktop app):** after a Windows autostart launch, update only the enabled projects once, 60 seconds after start
- **One-click installer (desktop app):** per-user setup with Start Menu (and optional desktop) shortcut — no administrator rights needed
- **App self-update (desktop app):** checks GitHub Releases shortly after start, verifies the download's SHA-256 checksum, and only installs after you click "Install update"

## Requirements

- Windows
- [TortoiseSVN](https://tortoisesvn.net/) installed at `C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe`
- Access to your SVN repositories (network or VPN, if required)

## Quick Start

1. Download `update-all-SVN.bat` from this repository.
2. Place it in the parent folder that contains all your SVN projects:

   ```
   D:\All Projects\
   ├── update-all-SVN.bat
   ├── Project A\
   ├── Project B\
   ├── Project C\
   └── ...
   ```

3. Double-click `update-all-SVN.bat`.

A TortoiseSVN update window opens for each project in turn. When all projects are done, a completion message is shown.

## How It Works

```mermaid
flowchart TD
    A([Double-click update-all-SVN.bat]) --> B{TortoiseProc.exe found?}
    B -- No --> C[Show error and exit]
    B -- Yes --> D[Get next subfolder]
    D --> E{Contains a .svn folder?}
    E -- No --> D
    E -- Yes --> F[Run TortoiseSVN update and wait]
    F --> G{More subfolders?}
    G -- Yes --> D
    G -- No --> H([Show completion message])
```

Key behaviors:

| Behavior | Details |
|---|---|
| First-level folders only | Only direct subfolders are checked; the search is not recursive |
| Working copy detection | A folder counts as a working copy if it contains a `.svn` folder |
| Sequential updates | Projects are updated one at a time, not in parallel |
| Auto-close | The dialog closes by itself only when the update finishes without errors or conflicts |

## Batch: Run Automatically at Windows Startup

1. Right-click `update-all-SVN.bat` and choose **Create shortcut**.
2. Press `Win + R`, type `shell:startup`, and press **Enter**.
3. Move or copy the shortcut into the Startup folder.
4. Restart Windows, or log out and back in, to test it.

Only the shortcut goes into the Startup folder. The original `.bat` file stays where it is.

> Auto-start is best when you need daily updates. If your projects often have conflicts, running the script manually gives you better control.

## Configuration

If TortoiseSVN is installed in a different location, edit this line at the top of `update-all-SVN.bat`:

```bat
set "TORTOISEPROC=C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe"
```

## Installation (desktop app)

**Option 1 — installer (recommended):** download `SVN-Update-Assistant-Setup-<version>.exe` from [GitHub Releases](https://github.com/ardiputracode/svn-update-assistant/releases) and run it. It installs per user (no UAC/admin prompt) into your local Programs folder, adds a Start Menu shortcut (the desktop shortcut is optional), and adds an uninstall entry under **Settings > Apps**. Because the binaries are not code-signed yet, Windows SmartScreen may show a warning — choose **More info > Run anyway** if you downloaded the file from the official release page and verified its SHA-256 checksum in `SHA256SUMS.txt`.

**Option 2 — portable:** download `svn-update-assistant.exe` from the same release page and run it from any writable folder. No installation is needed; your settings still live under `%APPDATA%\svn-update-assistant\`.

**Updating:** the desktop app checks GitHub Releases 10 seconds after every launch (toggleable under **Settings > Updates**, or check manually with **Check now**). When a newer version exists you get a log line and a toast; nothing installs until you click **Install update**. The download is verified against `SHA256SUMS.txt` before the app replaces itself and relaunches, and installation is refused while an SVN update run is active. The batch file (`update-all-SVN.bat`) is never updated automatically.

**Uninstalling:** use the uninstaller in **Settings > Apps** (or the install folder's `unins000.exe`). It removes the program files, shortcuts, and the app's Windows autostart entry, but keeps your `config.json` and daily logs so a later reinstall (or the portable exe) picks up where you left off. Delete `%APPDATA%\svn-update-assistant\` manually if you also want those gone.

## Desktop GUI (Rust + Iced)

A native desktop app (`svn-update-assistant.exe`) implements the same workflow as the `.bat` file, with a project list, live log, notifications, and a webhook. The `.bat` file remains unchanged as a fallback.

**Behavior parity with the `.bat`:**

- `TortoiseProc.exe` is validated before any update starts; the run aborts with a clear log error when it is missing.
- Only first-level folders containing a `.svn` entry (file or folder) are treated as working copies — never recursive.
- Updates run strictly one project at a time via `TortoiseProc.exe /command:update /path:<folder> /closeonend:1`, so a conflict dialog stays open for review.
- Because TortoiseProc's GUI returns no structured result, a clean process exit is recorded as *inferred* success (`Succeeded (inferred from clean exit)` in the log). Accurate per-revision results would require an `svn.exe` CLI mode, which is out of scope for now.

**Build and run** (requires a stable Rust toolchain with the MSVC target, plus the Visual Studio C++ build tools and Windows SDK):

```bat
cargo run
cargo build --release   :: produces target\release\svn-update-assistant.exe
```

**Usage:**

1. Click **Add Parent Folder** and pick a folder that directly contains your SVN working copies. Each parent can be removed again with its **Remove** button. Alternatively, click **Add Folder** to add one single working-copy folder directly (useful when working copies are scattered); a folder without a `.svn` inside is kept in the list with a visible error instead of becoming a project. Single folders are also removable and are remembered across restarts like parent folders.
2. Working copies appear with an enable checkbox (remembered across restarts), status, last run time, and duration.
3. **Update All** updates every enabled project; **Update Selected** updates the enabled projects currently shown by the search/status filter; each row's **Update** button updates just that project. **Stop** terminates the currently running update.
4. The log panel below the project table streams every line live; **Copy** copies it, **Export** saves it to a file, **Clear** clears the panel only (daily log files stay on disk), and **Stick to bottom** keeps the newest line visible. The log panel exists only on the **Projects** page.
5. The tabs at the top switch between the **Projects** page (folders, project table, log) and the **Settings** page. **Settings** holds the `TortoiseProc.exe` path (with a file picker and Found/Not found indicator), the notification mode, webhook settings with a **Test** button, the log retention in days, and the startup/tray options. While an update is running, the **Stop** button in the header stays visible on both pages.
6. **Startup and tray options** live on the **Settings** page:
   - **Start with Windows** creates a per-user entry in the Windows Run key (no admin rights) that launches the app with `--minimized` after you sign in. Removing the check removes the entry.
   - **Start minimized** opens the app hidden in the system tray on a normal launch.
   - **Minimize to tray on close** makes the window's X button hide the window instead of exiting. Use the tray menu's **Show** to reopen it and **Quit** to really exit. A left click or double click on the tray icon also shows the window.
   - **Auto-update on startup** updates the enabled projects 60 seconds after a Windows autostart launch only. Manual launches never auto-update, and quitting before the delay cancels it. The settings page reports whether the system tray is active.
7. **App updates** live in the **Updates** section of the Settings page: the current version, an "Automatically check for app updates" toggle (on by default; checks GitHub Releases 10 seconds after start, failures are log-only), a **Check now** button, the check status, and **Install update** when a newer version is available. Installing is blocked while an SVN update run is active.

> Note: this is the *app's own* self-update. "Auto-update on startup" above is the separate feature that updates your SVN projects after a Windows autostart launch.

If the system tray cannot be created, the app logs a warning, never hides the window, and the X button keeps exiting normally. Quitting while an update is running cancels the run first and exits when the current update has stopped.

**Autostart caveats:**

- The Windows entry stores the path of the executable that was running when you enabled the option. Enabling it from a `cargo run` debug build points Windows at the debug executable; re-enable it from `target\release\svn-update-assistant.exe` for normal use.
- Moving the release executable after enabling autostart leaves the old path behind. Launch the executable once from its new location and the app rewrites the entry automatically at boot (when **Start with Windows** is still enabled).
- If all startup/tray options are off, the app behaves as before: it starts visible, X exits, and no update runs automatically. It still creates a tray icon with Show/Quit while it is running.

**Where data is stored** (under `%APPDATA%\svn-update-assistant\`):

| File | Purpose |
|---|---|
| `config.json` | Parent folders, individually added single folders, per-project enabled flags, TortoiseProc path, notification mode, webhook settings, log retention, and startup/tray options |
| `logs\svn-update-assistant-YYYY-MM-DD.log` | Append-only daily logs, pruned after the configured retention days (default 30) |

**Notifications:** a Windows toast can be sent for every finished project, failures only, one summary per run, failures + summary (default), or never.

**Webhook:** when enabled, the app POSTs JSON (5 s timeout, one retry, never blocks the run on failure) for the events you enable:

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

`event` is `project_finished` or `run_finished` (the latter omits the project fields and reports `succeeded`/`failed`/`cancelled` for the whole run). `trigger` is `toolbar`, `selected`, `single project`, or `startup` (the delayed startup auto-update).

**Tests:** `cargo test` runs the automated suite (config round-trips, scanning, sequential runner/cancel against a compiled stub executable, log retention, webhook delivery to a local receiver, tray icon decoding/menu mapping, autostart command comparison, app update release parsing/version comparison/checksum verification/loopback download, and App state transitions for close-to-tray/quit/startup auto-update/app updates — no real working copy is ever updated). `cargo test send_real_toast_smoke -- --ignored --nocapture` shows a real Windows toast as a manual smoke check. `cargo test registry_sync_smoke -- --ignored --nocapture` writes and removes a test-only value under the real HKCU Run key as a manual autostart check.

## How Much Time Does It Save?

Estimates for updating 5 projects (about 12 seconds of manual clicking and 20 seconds of update time per project):

| | Manual | Double-click | Auto-start |
|---|---|---|---|
| Your own effort | ±1 minute | ±5 seconds | 0 seconds |
| Time until everything is updated | ±2.7 minutes | ±1.8 minutes | ±1.7 minutes |

Actual results depend on the number of projects, network speed, and project size.

## Project Identity

| Item | Value |
|---|---|
| Product name | SVN Update Assistant |
| Executable | `svn-update-assistant.exe` |
| Repository | [github.com/ardiputracode/svn-update-assistant](https://github.com/ardiputracode/svn-update-assistant) |
| Package name | `svn-update-assistant` |

## Roadmap

- [x] Desktop app with folder picker (Rust + Iced; see "Desktop GUI" above)
- [x] Per-project status list (success is inferred from a clean TortoiseProc exit; conflict detection needs a future `svn.exe` mode)
- [ ] Built-in scheduled updates
- [ ] Recursive working copy discovery
- [x] Update logs and notifications
- [x] Configurable TortoiseSVN path in the UI
- [x] System tray residency, start with Windows, and startup auto-update (autostart launches only)
- [x] App self-update (GitHub Releases check, SHA-256 verified, user-confirmed install; works for installed and portable copies)
- [x] One-click per-user installer with custom app icon and version info
- [ ] Single-instance guard and dynamic tray status

## Disclaimer

SVN Update Assistant is an independent tool and is not affiliated with Apache Subversion or TortoiseSVN. It only calls the TortoiseSVN installation already present on your computer.

## Credits

Developed by [Ardi Putra](https://github.com/ardiputracode). This project — including the entire codebase — was fully written with AI assistance, designed and directed by its author.

## License

This project is licensed under the MIT License. See the [LICENSE](LICENSE) file for details.
