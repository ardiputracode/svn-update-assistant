# Migration from Iced GUI to tiny-skia

Status: completed (2026-12-19)

## Goal and done-criteria
- Replace the Iced GUI framework (wgpu/GPU rendering) with tiny-skia (software rasterizer, CPU) to reduce application idle RAM usage.
- Core app functionality remains intact: SVN folder scanning, sequential updates via TortoiseProc.exe, log panel, toast notifications, webhook, autostart, system tray, and self-update.
- Done when `cargo build --release` succeeds, the app launches, and all features present in the Iced version still work (as verified within this plan).

## Completed (Tasks 1–5)

### Task 1: Feasibility analysis and Cargo.toml adjustment — DONE
- Removed `iced` dependency
- Added `winit` 0.30, `tiny-skia` 0.12, `ab_glyph` 0.2, `softbuffer` 0.4, `raw-window-handle` 0.6, `arboard` 3
- `cargo check` clean with no `iced` references

### Task 2: Basic window and event loop — DONE
- `src/main.rs` rewritten using `winit` 0.30 `EventLoop::run_app()` with `ApplicationHandler` trait
- `softbuffer` 0.4 used to present tiny-skia pixels to the window
- 1150×760 window, custom ICO icon, can be closed via X button
- `raw-window-handle` 0.6 for `DisplayHandle`/`WindowHandle` interop

### Task 3: Basic widgets — DONE
- New `src/ui/widget.rs`: `Text`, `Button`, `Checkbox`, `TextInput`, `PickList`
- Each widget implements `size()`, `paint()`, `event()` with hover/press/focus states
- Text rendering via `ab_glyph` 0.2 with system font (Segoe UI preferred, fallback Arial/Tahoma)

### Task 4: Layout and scroll area — DONE
- New `src/ui/layout.rs`: `Column`, `Row`, `ScrollArea` containers
- Layout tree computes position/size per node; paint and event dispatch walk the tree
- `ScrollArea` supports vertical scrolling with offset

### Task 5: Migrate main UI from Iced to custom GUI — DONE
- `AppState` replaces Iced's `App`; owns all app state (config, projects, log, run state, settings)
- `AppMessage` replaces Iced's `Message` enum
- `AppState::handle_message()` replaces `update()`
- `AppState::build_ui()` replaces `view()`
- Projects page: toolbar, parent folders, search/filter, project table, log panel
- Settings page: TortoiseProc path, notifications, webhook, log retention, startup/tray, updates

### Task 6: Integrate worker/runner without Task::sip — DONE (2026-12-19)
- `src/worker.rs`: `Task::sip`/`sipper` removed; replaced with `mpsc::unbounded_channel` + `tokio::spawn`
- `WorkerCommand::StartRun` sends `RunRequest` + cancel flag to background tokio runtime
- `WorkerEvent` streamed back to UI via unbounded channel
- Background tokio runtime spawned on a separate thread for runner + app update tasks
- Widget events wired end-to-end: widgets carry stable `WidgetKey`s, `AppState::apply_widget_event` maps them to `AppMessage`s (mouse press/release, keyboard/Char, wheel scrolling, pick lists)
- Persistent interaction state in `AppState` (hover/pressed/focused widget, text carets, opened pick list, scroll offsets) injected into rebuilt widgets each frame
- Fixed text metrics (advance divided by units-per-em), alpha-blended glyph painting, DPI-scale-aware painting; `ScrollArea` reports its viewport height and clips/scrolls correctly with a scrollbar thumb
- Restored stubs: Settings page (all sections), log header actions, toast + webhook side effects (background thread), Test webhook, app-update result channel, tray creation + Show/Quit polling, close-to-tray/quit-while-running handling, 60 s startup auto-update and 10 s app-update timers (`ControlFlow::WaitUntil`, no busy repaint)

### Task 7: Full regression test and release build — DONE (2026-12-19)
- `cargo test`: 89 unit tests + `tests/subsystem.rs` pass (includes new regression tests for text width, scroll-area height, button/checkbox dispatch, widget-event mapping, idle quit)
- `cargo build --release` succeeds; launch verified on Windows
- Screenshot QA (PrintWindow + synthetic mouse/keyboard messages): Projects and Settings pages render correctly (dark theme parity with Iced); search typing, status-filter pick list (open/select), checkbox toggles (on→off, config unchanged), Update All with missing TortoiseProc (error in status + log), resize to 900×620, and the 10 s app-update check (result logged) all verified visually
- Idle memory on the dev machine: ~16 MB private / ~33 MB working set after 14 s idle, near-zero CPU (no continuous repaint)
- Not exercised live: a real SVN update (no TortoiseProc.exe on the dev machine; runner logic unchanged and covered by existing stub-executable tests), real toast delivery, tray icon clicks (tray creation verified via Settings "System tray: Active"; Quit/Show logic unit-tested), native file dialogs

## Chosen design
- Replace `iced` dependency with `winit` (windowing + input) + `tiny-skia` (software 2D rasterizer) + `ab_glyph` for text rendering
- Custom GUI toolkit under `src/ui/`: `window` (in main.rs), event loop, layout (column/row), widgets (button, checkbox, text, text input, scroll area, dropdown/pick_list)
- `src/main.rs` rewritten in full: remove `App::boot`/`update`/`view` from Iced, replace with winit `run_app()` + `ApplicationHandler`
- `src/worker.rs`: remove `iced::task` dependencies, replace with `tokio::task` + mpsc channel directly to UI state
- Layout remains a single window: toolbar, search/filter, project table, bottom log panel, and Settings page

## Alternatives considered
- Keep Iced + optimizations: RAM drops only slightly, not dramatically.
- egui/eframe: easier because widgets exist, but not "tiny-skia only" as requested.
- tiny-skia + winit + custom widgets: lowest RAM (no GPU context), high development cost.

## Interfaces and data changes
- `Cargo.toml`: removed `iced`, added `winit`, `tiny-skia`, `ab_glyph`, `softbuffer`, `raw-window-handle`, `arboard`
- `src/main.rs`: fully rewritten, no longer uses `iced::Application`; uses winit `run_app()` + `ApplicationHandler`
- `src/worker.rs`: removed `iced::task` dependencies, replaced with `tokio::task` + mpsc channel
- New files: `src/ui/mod.rs`, `src/ui/drawing.rs`, `src/ui/layout.rs`, `src/ui/widget.rs`
- Config file (`config.json`) and daily log files keep the same format.

## Risks and open questions
- tiny-skia is only a rasterizer, not a GUI framework: buttons, text input, scroll, and layout must be built from scratch (high cost — completed 2026-12-19; the custom toolkit under `src/ui/` now covers every screen).
- Text rendering in tiny-skia requires ab_glyph and custom font setup; binary size and RAM stay small.
- System tray (`tray-icon`) and Windows toast (`tauri-winrt-notification`) integration needs verification on Windows (tray module unchanged from Iced version; tray creation + Settings status verified live, real tray clicks and toasts not exercised).
- RAM measured on the dev machine: ~16 MB private memory at idle (no GPU context, no continuous repaint). No Iced baseline was measured for comparison.
- Widget event results are now dispatched to `AppMessage` handlers — click handlers for Update All/Selected/Single, Add Parent/Standalone Folder, Rescan, Settings toggles, etc. are connected and QA-verified.
- Known minor cosmetic issue: at narrow window widths the Settings "Found/Not found" indicator can touch the right edge of the scroll viewport.

## Approval
- Status is `completed`. Tasks 1–7 are complete (2026-12-19).