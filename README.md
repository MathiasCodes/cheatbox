# Cheatbox

Cheatbox is a launcher popup for looking up your own keyboard shortcuts and shell commands.
A global hotkey opens it above the application you are working in; you search, press `Enter` and the keys or the command are on the clipboard.

The behaviour, the data format and the design decisions are described in the [technical specification](docs/Technical_Specification.adoc).

## Platforms

| Platform | Support |
|---|---|
| Windows 11 | Full support |
| KDE Plasma 6 on Wayland | Full support through a KWin script that Cheatbox loads itself at start-up |
| Other Wayland desktops | Basic: bind a desktop shortcut to `cheatbox show`; no context filter, no window placement |

## Usage

Start `cheatbox`, for example at login; it stays in the background with the popup hidden.

- `Win+Y` (Windows) or `Meta+Y` (KDE) shows or brings the popup forward; pressing it again while the popup is active leaves the search and context unchanged. Use `Esc` to hide it.
  On KDE the shortcut is changed in the system settings ("Cheatbox: show popup").
  On KDE an active repeat also resumes redraws if a delayed focus-loss event stopped them; a newly shown or minimised popup still waits for focus before painting.
- Type to search; several words narrow the result.
- If the application in the foreground is declared in an environment's `detect` section, the list is restricted to that environment.
  `Backspace` in the empty search field removes this context filter.
- `Enter` copies the selected command or keys to the clipboard and closes the popup.
- `Ctrl+E` edits the selected entry, `Ctrl+N` creates a new one in the edit window.
- `Esc` closes the popup.

### Command line

| Command | Action |
|---|---|
| `cheatbox` | Start in the background; if already running, show the popup |
| `cheatbox show` | Show or bring forward the popup; leave it unchanged if already active |
| `cheatbox quit` | Ask the running instance to exit |

`show` starts Cheatbox first if it is not running. On other Wayland desktops, bind your desktop shortcut to `cheatbox show`.

## Data

Entries live in TOML files in the data directory (default `~/Cheatbox-Data`), one file per environment:

```toml
name = "Firefox"

[detect]
windows = ["firefox.exe"]
kde = ["firefox"]

[[shortcuts]]
name = "Open add-ons"
keys = "Ctrl + Shift + A"
category = "Miscellaneous"

[[commands]]
name = "Show profile directory"
command = 'explorer.exe "%APPDATA%\Mozilla\Firefox\Profiles"'
os = "windows"
```

Files are reloaded every time the popup opens, so you can also edit them in any editor.
The edit window keeps comments and formatting when it saves.
See the specification for all fields and the key notation.

## Configuration

An optional `config.toml` is read from `%APPDATA%\Cheatbox\` on Windows and `~/.config/cheatbox/` (`$XDG_CONFIG_HOME/cheatbox/`) on Linux:

```toml
data_dir = "~/Cheatbox-Data"   # data directory
hotkey = "Super+Y"              # Windows only; on KDE use the system settings
hide_on_focus_loss = true       # close the popup when it loses focus
```

## Building and checking

```sh
cargo build --release
./check.sh
```

`check.sh` runs `cargo fmt --check`, `cargo clippy` with warnings denied and the tests for the whole workspace.
The author builds in a Docker container and cross-compiles the Windows executable with the `x86_64-pc-windows-gnu` target.

### Publish locally

On Linux or Windows in Git Bash, install a native release build with Bash, Rust (`cargo` and `rustc`) available:

```sh
./publish.sh --dry-run    # Preview without building or installing
./publish.sh              # Confirm with Enter (or cancel with n)
./publish.sh --force      # Skip confirmation
./publish.sh --verbose    # Show build output
```

Run `./publish.sh --help` for all options. The script builds only `cheatbox` with the locked dependencies in its own repository, then installs it at `~/.local/bin/cheatbox` on Linux or `%USERPROFILE%\AppData\Local\bin\cheatbox.exe` on Windows (Git Bash requires `cygpath`). Ensure that directory is on your `PATH`. The script refuses an existing symlink at the destination and stages the new executable there before replacing the old one; if replacement is blocked on Windows, close Cheatbox and retry. On Linux it also installs the desktop entries and the icon below `~/.local/share`, so that KDE shows Cheatbox's windows with their icon and name. Restart any running Cheatbox after installation. Configuration and data directories are unchanged.

Without a local Rust toolchain, build the executable elsewhere, for example in a Docker container, and install it with `--binary`; the script then neither needs nor runs `cargo`:

```sh
./publish.sh --binary target/docker-windows/release/cheatbox.exe
```

On Windows the file must be an `.exe`; Windows paths such as `C:\Tools\cheatbox.exe` are accepted.

On Windows, prefer the MSVC executable that GitHub Actions builds.
The repository is private, so download it in the browser while signed in to GitHub: `cheatbox.exe` and `cheatbox.exe.sha256` from the latest release, or for a build of `main` without a release, the artifact `cheatbox-windows-x64` (a ZIP with both files) from a run of the workflow "Windows", which you start by hand under Actions.
Then check and install it from the download folder:

```sh
(cd ~/Downloads && sha256sum -c cheatbox.exe.sha256)
./publish.sh --binary ~/Downloads/cheatbox.exe
```

### Release

1. Increase `version` in `Cargo.toml` and build once, so that `Cargo.lock` takes over the new version.
2. Commit and push to `main`.
3. On GitHub, under Actions, run the workflow "Windows release" on `main`.

The workflow refuses a version that is not higher than the last release, checks and builds Cheatbox, creates the tag `v<version>` and publishes the release with `cheatbox.exe` and `cheatbox.exe.sha256`.
Do not create `v*` tags by hand.

## Migration from the YAML format

The earlier Go/Wails version stored one YAML file per entry in `Commands/` and `Shortcuts/`.
`cheatbox-migrate` converts this data into one TOML file per environment in an empty target directory:

```sh
cargo run --release -p cheatbox-migrate -- <old data dir> <new data dir>
```

Review the result before deleting the old files.

## Licence

MIT, see [LICENSE](LICENSE).
