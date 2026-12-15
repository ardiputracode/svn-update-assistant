# SVN Update Assistant

> **Simplify and Automate SVN Updates.**
> From repetitive manual updates to one-click project synchronization.

---

## 1. App Identity

| Item | Value |
|---|---|
| Product name | `SVN Update Assistant` |
| Tagline | Simplify and Automate SVN Updates |
| Executable | `svn-update-assistant.exe` |
| Repository | `svn-update-assistant` |
| Package name | `svn-update-assistant` (Cargo crate and binary, `Cargo.toml:2,9-11`) |
| Build `productName` | Not applicable (no npm/package.json build) |
| Current form | Rust + Iced desktop GUI (`src/`, primary interface) plus batch fallback `update-all-SVN.bat` |

> Note: there is no `package.json` in this repository. The lowercase
> `svn-update-assistant` name is the Cargo package and binary name.

### Disclaimer

SVN Update Assistant is an independent tool and is not affiliated with Apache Subversion or TortoiseSVN. It simply calls the TortoiseSVN installation already present on your computer.

---

## 2. Background

Projects are maintained across multiple SVN working copies, with each project stored in its own folder. When several projects need to be updated, the standard workflow repeats the same action for every project:

```
Open folder → Right-click → SVN Update → Wait → Close
```

For a large number of projects this becomes repetitive and forces users to monitor each update individually. The goal is to simplify it into:

> **One click → Update all projects**

### The Challenge

Updating multiple SVN projects previously meant opening each project folder and starting TortoiseSVN Update one at a time. This process is:

- **Repetitive:** the same update action must be performed for every project.
- **Time-consuming:** users wait and repeat the process across many working copies.
- **Manual:** each project requires individual interaction.
- **Easy to overlook:** one or more projects may accidentally be skipped.

---

## 3. The Solution

A simple Windows batch utility automates the SVN update process across multiple project folders.

**File name:** `update-all-SVN.bat`

It acts as a centralized **Update All** button for the SVN working copies inside the parent directory, and it uses the existing TortoiseSVN installation, so no additional software is required.

### Prerequisites

- Windows
- TortoiseSVN installed at `C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe`
- The script placed in the parent folder that contains all SVN projects

### How to Use

1. Download the file.
2. Place it in the parent folder that contains all your SVN projects (for example `D:\All Projects\`).
3. Double-click `update-all-SVN.bat`.

### Example Folder Structure

```
D:\All Projects\
│
├── update-all-SVN.bat
├── Project A\
├── Project B\
├── Project C\
├── Project D\
├── Project E\
└── ...
```

### How It Works

The utility is designed to:

- Update multiple SVN working copies sequentially.
- Process each project automatically without manual right-click actions.
- Display update progress through Command Prompt.
- Wait for each update to finish before moving to the next project.
- Keep the update dialog visible when an error or conflict requires attention.
- Continue through the remaining projects.
- Display a final completion message when the process finishes.

### Before and After

**Before:** updating several projects manually, each requiring separate user interaction.

```
Project A → SVN Update → Wait
Project B → SVN Update → Wait
Project C → SVN Update → Wait
Project D → SVN Update → Wait
...
```

**After:** simply run:

```
update-all-SVN.bat
```

The utility processes the projects one by one while displaying progress. Users can leave it running and return once the updates are complete.

---

## 4. Script Details

### Key Behaviors

| Behavior | Explanation |
|---|---|
| First-level folders only | The script checks direct subfolders only; it does not search deeper (not recursive) |
| Working copy detection | A folder is treated as a working copy if it contains a `.svn` folder; other folders are skipped |
| Sequential | `start /wait` makes updates run one at a time, not in parallel |
| `/closeonend:1` | The TortoiseSVN dialog closes automatically when the update finishes without errors or conflicts; otherwise it stays open for review |
| Upfront validation | If `TortoiseProc.exe` is not found, the script shows an error message, pauses, then exits with code 1 |
| Working directory | `cd /d "%~dp0"` ensures the script runs from its own location, not from wherever it was launched |

### Script Flow

```mermaid
flowchart TD
    A([Start]) --> B[Set path to TortoiseProc.exe]
    B --> C["Change directory to script folder (%~dp0)"]
    C --> D{TortoiseProc.exe exists?}
    D -- No --> E[Show error message]
    E --> F[pause]
    F --> G([Exit with code 1])
    D -- Yes --> H[Show 'updating all working copies' message]
    H --> I[Get next subfolder]
    I --> J{More subfolders?}
    J -- No --> N[Show completion message]
    J -- Yes --> K{Contains a .svn folder?}
    K -- No --> I
    K -- Yes --> L[Show 'Updating folder: name']
    L --> M["Run TortoiseProc /command:update<br/>/path:folder /closeonend:1<br/>(wait until finished)"]
    M --> I
    N --> O[pause]
    O --> P([End])
```

---

## 5. Automatic Run at Windows Startup

The utility can also run automatically whenever Windows starts and the user logs in.

### Setup Instructions

1. Locate `update-all-SVN.bat`.
2. Right-click the file and select **Create shortcut**.
3. Press `Win + R`.
4. Type `shell:startup` and press **Enter**.
5. Move or copy the shortcut for `update-all-SVN.bat` into the Startup folder.
6. Restart Windows, or log out and log in again, to test the automatic execution.

> The original `.bat` file does not need to be moved. Only the shortcut should be placed inside the Windows Startup folder.

### Startup Flow

```mermaid
flowchart TD
    A([Windows starts]) --> B[User logs in]
    B --> C[Startup shortcut launches]
    C --> D[update-all-SVN.bat runs automatically]
    D --> E[All configured SVN projects are updated]
    E --> F([Review any errors or conflicts])
```

### Important Notes

- Make sure TortoiseSVN is installed and accessible.
- Confirm that the user has permission to access all SVN working copies.
- The computer must be connected to the required network or VPN.
- Review any SVN conflicts or errors displayed during the update.
- Automatic startup is recommended only when daily SVN updates are required.
- If projects frequently contain conflicts, running the utility manually may provide better control.

---

## 6. How Much Effort Does It Save?

Example: updating 5 projects.

**Manually:** open each folder, right-click, choose SVN Update, wait, then close the window. That is 5 rounds of clicking, about 1 minute of hands-on work.

**With `update-all-SVN.bat`:** double-click one file and all 5 projects are updated automatically, about 5 seconds of hands-on work.

**With auto-start:** the updates run by themselves when you log in to Windows. You do nothing at all.

| Value | Manual | Double-click | Auto-start |
|---|---|---|---|
| Your own effort | ±1 minute | ±5 seconds | 0 seconds |
| Time until everything is updated | ±2.7 minutes | ±1.8 minutes | ±1.7 minutes |
| Effort saved | - | ±92% | 100% |
| Time saved | - | ±34% | ±38% |

> These numbers are estimates (about 12 seconds of manual clicking and 20 seconds of update time per project). Actual results depend on the number of projects, network speed, and project size.

### What This Means

- You no longer need to open, click, and wait for each project.
- You can start the update and do other work while it runs.
- No project gets skipped by accident.
- The more projects you have, the more time and effort you save.

---

## 7. Benefits at a Glance

| Benefit | Impact |
|---|---|
| ⚡ Faster | Reduces repetitive manual actions when updating multiple projects |
| 🔄 Automated | Performs SVN updates sequentially without repeated user interaction |
| 📏 Consistent | Uses the same update process across all targeted working copies |
| 👀 Visible | Provides progress and keeps errors or conflicts visible for review |
| 🖱 Simple | Reduces the workflow to a single double-click |
| 🧩 Lightweight | Uses the existing TortoiseSVN installation without additional software |
| 🚀 Auto-start | Can run automatically after Windows login through the Startup folder |

---

## 8. Goal

Reduce repetitive SVN maintenance tasks by turning multiple manual project updates into a simple, one-click workflow. The utility automates the repetitive steps while keeping users in control of reviewing errors, conflicts, and update results.

---

## 9. Roadmap (App Version)

In line with the "Simplify and Automate" branding, the desktop app
(`svn-update-assistant.exe`) now implements most of the original app ideas:

- [x] Pick parent folders through a GUI (no need to place the script inside them);
  individually added single folders are also supported
- [x] A list of working copies with per-folder status (success is inferred from a
  clean TortoiseProc exit; accurate conflict detection needs a future `svn.exe` mode)
- [ ] Built-in scheduled updates (no Startup folder shortcut needed)
- [ ] Recursive working copy discovery
- [x] Update result logs (live panel plus append-only daily log files)
- [x] Notifications when updates finish or fail (Windows toasts)
- [x] A configurable TortoiseSVN path setting
- [x] System tray residency, start with Windows, and startup auto-update
  (autostart launches only)
- [x] App self-update from GitHub Releases (SHA-256 verified, user-confirmed;
  installed and portable copies alike)
- [x] One-click per-user installer with the custom logo, plus portable exe
  releases with `SHA256SUMS.txt` checksums
