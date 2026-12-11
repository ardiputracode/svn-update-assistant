# SVN Update Assistant

> **Simplify and Automate SVN Updates.**

Update all your SVN working copies with a single double-click. SVN Update Assistant walks through every project folder in a parent directory and runs a TortoiseSVN update on each one, so you no longer have to open, right-click, and wait for every project by hand.

---

## Features

- **One-click update:** updates every SVN working copy in the folder where the script lives
- **Sequential and safe:** waits for each update to finish before starting the next one
- **Visible errors:** the TortoiseSVN dialog stays open when an update has errors or conflicts
- **No extra software:** uses your existing TortoiseSVN installation
- **Optional auto-start:** can run automatically every time you log in to Windows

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

## Run Automatically at Windows Startup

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
| Executable | `SVNUpdateAssistant.exe` |
| Repository | `svn-update-assistant` |
| Package name | `svn-update-assistant` |

## Roadmap

- [ ] Desktop app (`SVNUpdateAssistant.exe`) with folder picker
- [ ] Per-project status list (success, failed, conflict)
- [ ] Built-in scheduled updates
- [ ] Recursive working copy discovery
- [ ] Update logs and notifications
- [ ] Configurable TortoiseSVN path in the UI

## Disclaimer

SVN Update Assistant is an independent tool and is not affiliated with Apache Subversion or TortoiseSVN. It only calls the TortoiseSVN installation already present on your computer.

## License

Add your license here (for example, MIT).
