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
- The environments whose `detect` section matches the window in the foreground form the context and are shown as chips in front of the search field.
  Without a search term, only their entries are listed; with one, their matches come first and those of all other environments follow.
- Type `@` and part of a name to add another environment as a chip; `Backspace` in the empty search field removes the last chip.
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

### Terminal tools

An environment can be detected by the window title with `detect.title`, for example `title = ["Yazi: *"]`.
Commands that set no title of their own, such as `tail -f` or `less`, need a shell hook that shows the running command as the window title.
Add it at the end of your shell's start-up file.
An environment for the tool then declares a matching title pattern, for example `title = ["tail *"]` while `tail -f app.log` runs.

Bash 4.4 or later (`~/.bashrc`, also Git Bash):

```bash
# Cheatbox: show the running command as the window title
__cheatbox_title() {
  [[ $__cheatbox_title_armed ]] || return
  __cheatbox_title_armed=
  printf '\e]0;%s\a' "${BASH_COMMAND//[[:cntrl:]]/ }"
}
trap __cheatbox_title DEBUG
PS0+='${PS0:0:$((__cheatbox_title_armed=1, 0))}'
```

zsh (`~/.zshrc`):

```zsh
# Cheatbox: show the running command as the window title
__cheatbox_title() { print -rn -- $'\e]0;'"${1//[[:cntrl:]]/ }"$'\a' }
autoload -Uz add-zsh-hook
add-zsh-hook preexec __cheatbox_title
```

- Bash shows the first command of the line (`git log` in `git log | less`), zsh the whole line.
- The hook does not reset the title at the prompt.
  Git Bash, Arch Linux's `/etc/bash.bashrc` and oh-my-zsh do that already; otherwise set a title at the prompt yourself, or a finished tool stays in the title.
- The bash hook uses the `DEBUG` trap and cannot be combined with other uses of it, such as bash-preexec.
- In Windows Terminal, the profile setting "Suppress title changes" (`suppressApplicationTitle`) must be off.
- Tools that set their own title, such as yazi (`Yazi: ~/Downloads`), replace the hook's title and need no hook.

## Configuration

An optional `config.toml` is read from `%APPDATA%\Cheatbox\` on Windows and `~/.config/cheatbox/` (`$XDG_CONFIG_HOME/cheatbox/`) on Linux:

```toml
data_dir = "~/Cheatbox-Data"   # data directory
hotkey = "Super+Y"              # Windows only; on KDE use the system settings
hide_on_focus_loss = true       # close the popup when it loses focus
```

## Installation

Each GitHub release has `cheatbox-<version>-x86_64-pc-windows-msvc.zip` and `cheatbox-<version>-x86_64-unknown-linux-gnu.tar.gz` with `cheatbox`, `README.md` and `LICENSE`, plus `SHA256SUMS`.
The Linux archive also carries the desktop entries and the icon below `share/`, so that KDE shows Cheatbox's windows with their icon and name.
The Windows executable needs no VC++ Redistributable; the Linux executable is built on Ubuntu 24.04 and needs glibc 2.39 or later.

Install and update it with `install-tool` from [release-tools](https://github.com/MathiasCodes/release-tools), per user and without admin rights; it checks the SHA-256 digest.
The repository is private, so `install-tool` needs a token: `GH_TOKEN`, `GITHUB_TOKEN` or the one Git Credential Manager stores for `github.com`.

```sh
./install-tool.sh MathiasCodes/cheatbox-rust             # latest release
./install-tool.sh --restart MathiasCodes/cheatbox-rust   # update and restart a running Cheatbox
./install-tool.sh --from-file target/docker-windows/release/cheatbox.exe   # local build
```

The release declares Cheatbox as an app, so `install-tool` uses the app layout without `--app`; updates and local builds keep the layout of the existing installation.
Only a local build installed where Cheatbox is not installed yet needs `--app`.

On Windows this installs `%LOCALAPPDATA%\Programs\cheatbox\cheatbox.exe` and a Start-menu shortcut; on Linux `~/.local/bin/cheatbox` and the `share/` files in `~/.local/share`.
A running Cheatbox is renamed out of the way, so it can stay open during an update.
Configuration and data directories are unchanged.

## Building and checking

```sh
cargo build --release
./check.sh
```

`check.sh` runs `cargo fmt --check`, `cargo clippy` with warnings denied and the tests for the whole workspace.
On Linux it also runs clippy for the `x86_64-pc-windows-gnu` target, because most of `platform::windows` is not compiled on Linux; this needs `rustup` and, for `build.rs`, the MinGW-w64 `windres` and `gcc`.
The author builds in a Docker container (`rust-check.sh --windows`) and cross-compiles the Windows executable with the `x86_64-pc-windows-gnu` target.

The workflow "CI" (`.github/workflows/ci.yml`) is started by hand under Actions, so that pushes cost no runner minutes.
It runs `check.sh` on Linux and builds and tests Windows x64 (MSVC) and Linux x64 natively.

### Release

1. Increase `version` in `Cargo.toml` and build once, so that `Cargo.lock` takes over the new version.
2. Commit and push to `main`.
3. Tag the commit and push the tag:

   ```sh
   git tag -a v0.2.0 -m "Release 0.2.0"
   git push origin v0.2.0
   ```

The workflow "Release" checks that the tag matches the version, that the commit is on `main` and that no release exists yet.
It tests and builds Windows x64 and Linux x64, checks `cheatbox --version` and the static VC++ runtime, and publishes the release.
If a run fails, delete the draft release (if any) and the tag (`git push --delete origin v0.2.0`, `git tag -d v0.2.0`), fix the problem and tag again.

## Migration from the YAML format

The earlier Go/Wails version stored one YAML file per entry in `Commands/` and `Shortcuts/`.
`cheatbox-migrate` converts this data into one TOML file per environment in an empty target directory:

```sh
cargo run --release -p cheatbox-migrate -- <old data dir> <new data dir>
```

Review the result before deleting the old files.

## Licence

MIT, see [LICENSE](LICENSE).
