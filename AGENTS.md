# Cheatbox

Cheatbox is a launcher popup for keyboard shortcuts and shell commands (Rust, egui).
[docs/Technical_Specification.adoc](docs/Technical_Specification.adoc) is authoritative for behaviour, data format and design decisions.
Read it before changing behaviour, and update it in the same change when behaviour changes.

## Architecture

- Library `cheatbox::core` (`src/core`): data model, loading, key notation, search, writing, configuration.
  It must stay free of GUI and platform dependencies; its logic is tested there.
- Binary (`src/main.rs`, `src/cli.rs`): command line, single instance, then `ui::run`.
- `src/ui`: egui on an own integration of winit + egui-winit + egui_glow (`gl_window.rs`, `egui_window.rs`), **not eframe**.
  `app.rs` owns the event loop and both windows (`popup.rs`, `edit_window.rs`); each window has its own GL and egui context.
  `display.rs` and `shortcut_editor/recorder.rs` hold GUI-free logic so it can be tested.
- `src/platform`: `windows`, `linux` (D-Bus, embedded KWin script `kwin_script.js`) and `generic` (fallback), selected by `cfg` in `platform/mod.rs`; all three expose the same API.
  Win32 `unsafe` code lives only in `platform/windows/win32.rs`.
- `tools/migrate`: workspace member `cheatbox-migrate`, one-off YAML to TOML migration.

## Decisions and pitfalls

- egui is used without default features; `default_fonts` is required, otherwise all text renders as boxes.
- `winit` is pinned to `=0.30.13` to match egui 0.37 (and `glutin`/`glutin-winit`); upgrade them together.
- The shortcut editor records raw winit key events (`shortcut_editor/adapter.rs`), not egui events, which lose characters, dead keys, `AltGr` and `Super`.
  While recording, key presses and modifier changes are not passed to egui.
- KWin answers IME cursor-area updates with empty preedit events; `egui_window.rs` drops them, otherwise egui repaints forever.
- zbus 6 has no blocking API: the D-Bus service runs on its own thread inside `zbus::block_on`; outgoing calls use a short-lived connection.
  The D-Bus name is requested without allowing replacement and without queueing.
- On Windows the popup is shown with `ShowWindow`/`SetForegroundWindow` directly in the hotkey handler, not in a UI pass (focus after 5–10 ms instead of about 110 ms).
- Windows reports focus changes several times after start-up and after showing; hide on focus loss only after a delay and only if another window really is in the foreground.
- Wayland clients cannot show, hide or focus their own windows; on KDE the KWin script does this, and Cheatbox tracks the minimised state itself.
- Data files are written with `toml_edit`, format-preserving, to a temporary file that is then renamed (`core/write.rs`).
  Entries have no ids: an edit locates the entry by list, position and original values and fails if it changed on disk.
  Never rewrite whole files with `toml` serialisation.

## Conventions

- English with British spelling in code, comments, docs and messages.
- Read [docs/ui-styleguide.md](docs/ui-styleguide.md) before changing UI code; the look of the user interface follows it: no literal spacing, sizes, radii, font sizes or colours in UI code.
- Unit tests in a `#[cfg(test)] mod tests` next to the code; `tempfile` for file tests.
- `./check.sh` must pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
  On Linux it also runs clippy for `--target x86_64-pc-windows-gnu`, because most of `platform::windows` is not compiled on Linux; run it with `rust-check.sh --windows` (the image has the target and `windres`).
- There is no local Rust toolchain on the author's machine; builds and checks run in a Docker container.
- CI and releases call the shared workflows of `MathiasCodes/release-tools` (`.github/workflows/ci.yml`, `release.yml`).
  `ci.yml` is started by hand, so nothing runs on push; it runs `./check.sh` on Linux and builds and tests Windows (MSVC) and Linux natively.
  A release starts when the user pushes a tag `v<version>`; never create or push tags without being asked.
  The release workflow requires `cheatbox --version` to print `cheatbox <version>` and a statically linked VC++ runtime (`static_vcruntime` in `build.rs`).
