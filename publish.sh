#!/usr/bin/env bash
# Build and install the native Cheatbox executable for this user.
set -euo pipefail

readonly SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
readonly SCRIPT_VERSION=1.2.0
readonly APP_ID=io.github.cheatbox.Cheatbox
readonly ICON_SOURCE=resources/cheatbox.svg
readonly COLOR_RESET='\033[0m'
readonly COLOR_GREEN='\033[0;32m'
readonly COLOR_YELLOW='\033[1;33m'
readonly COLOR_RED='\033[0;31m'
readonly COLOR_BLUE='\033[0;34m'
force=0
dry_run=0
verbose_output=0
prebuilt=''

info() { printf "${COLOR_BLUE}•${COLOR_RESET} %s\n" "$*"; }
success() { printf "${COLOR_GREEN}✓${COLOR_RESET} %s\n" "$*"; }
warning() { printf "${COLOR_YELLOW}⚠${COLOR_RESET} %s\n" "$*"; }
error() { printf "${COLOR_RED}✗${COLOR_RESET} %s\n" "$*" >&2; }
verbose() { if (( verbose_output )); then printf "${COLOR_BLUE}→${COLOR_RESET} %s\n" "$*"; fi; }
fail() { error "$*"; exit 1; }

usage() {
    cat <<'EOF'
Usage: ./publish.sh [OPTIONS]

Build cheatbox in release mode and deploy to a platform-specific location:
  - Windows (Git Bash): %USERPROFILE%\AppData\Local\bin\cheatbox.exe
  - Linux: ~/.local/bin/cheatbox, plus desktop entries in
    ~/.local/share/applications and the icon in ~/.local/share/icons

Options:
  -h, --help         Show this help message and exit
  -v, --verbose      Enable verbose output (including build output)
  -n, --dry-run      Show what would be done without executing
  -f, --force        Skip confirmation prompts
  -b, --binary FILE  Deploy FILE instead of building; needs no Rust toolchain
  -V, --version      Show version and exit

Examples:
  ./publish.sh                  # Build and deploy with confirmation
  ./publish.sh --verbose        # Build with detailed output
  ./publish.sh --dry-run        # Preview actions without executing
  ./publish.sh --force          # Deploy without confirmation
  ./publish.sh --binary target/docker-windows/release/cheatbox.exe
                                # Deploy an executable built elsewhere
EOF
}

usage_error() {
    error "$*"
    printf "Try './publish.sh --help' for more information.\n" >&2
    exit 2
}

while (( $# )); do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        -V|--version) printf 'publish.sh version %s\n' "$SCRIPT_VERSION"; exit 0 ;;
        -n|--dry-run) dry_run=1 ;;
        -f|--force) force=1 ;;
        -v|--verbose) verbose_output=1 ;;
        -b|--binary)
            (( $# > 1 )) && [[ -n "$2" ]] || usage_error "$1 requires a file"
            prebuilt="$2"
            shift
            ;;
        *) usage_error "Unknown option: $1" ;;
    esac
    shift
done

printf 'Cheatbox Publisher\n==================\n\n'
verbose 'Detecting platform...'
case "$OSTYPE" in
    linux*)
        [[ -n "${HOME:-}" ]] || fail 'HOME is not set'
        target_dir="$HOME/.local/bin"
        binary=cheatbox
        platform=linux
        verbose 'Platform: Linux'
        ;;
    # Git Bash reports msys, but cygwin since Git for Windows ships bash 5.3.
    msys*|cygwin*)
        [[ -n "${USERPROFILE:-}" ]] || fail 'USERPROFILE is not set'
        command -v cygpath >/dev/null 2>&1 || fail 'cygpath is required in Git Bash'
        profile="$(cygpath -u "$USERPROFILE")" || fail 'could not convert USERPROFILE with cygpath'
        [[ -n "$profile" ]] || fail 'cygpath returned an empty profile path'
        target_dir="$profile/AppData/Local/bin"
        binary=cheatbox.exe
        platform=windows
        verbose 'Platform: Windows (Git Bash)'
        ;;
    *) fail "unsupported platform: $OSTYPE (use Linux or Windows Git Bash)" ;;
esac
success "Platform detected: $platform"

verbose 'Checking requirements...'
if [[ -n "$prebuilt" ]]; then
    # Accept Windows paths such as C:\Tools\cheatbox.exe as well.
    if [[ "$platform" = windows ]]; then
        prebuilt="$(cygpath -u "$prebuilt")" || fail "could not convert path with cygpath: $prebuilt"
    fi
    [[ -f "$prebuilt" && ! -L "$prebuilt" ]] || fail "not a regular file: $prebuilt"
    [[ "$platform" != windows || "$prebuilt" = *.[eE][xX][eE] ]] || fail "not a Windows executable (.exe): $prebuilt"
    source_binary="$prebuilt"
else
    command -v cargo >/dev/null 2>&1 || fail 'cargo is required (install Rust and Cargo, or use --binary)'
    command -v rustc >/dev/null 2>&1 || fail 'rustc is required (install Rust and Cargo, or use --binary)'
    # Cargo resolves a relative CARGO_TARGET_DIR from the repository root.
    target_dir_build="${CARGO_TARGET_DIR:-$SCRIPT_DIR/target}"
    [[ "$target_dir_build" = /* ]] || target_dir_build="$SCRIPT_DIR/$target_dir_build"
    source_binary="$target_dir_build/release/$binary"
fi
success 'All requirements met'

destination="$target_dir/$binary"
target_display="$target_dir"
if [[ "$platform" = windows ]]; then
    target_display="$(cygpath -w "$target_dir" 2>/dev/null)" || target_display="$target_dir"
    [[ -n "$target_display" ]] || target_display="$target_dir"
fi

if (( ! force && ! dry_run )); then
    printf '\n'
    if [[ -n "$prebuilt" ]]; then
        warning "This will deploy $prebuilt to $target_display"
    else
        warning "This will build and deploy cheatbox to $target_display"
    fi
    # A single key suffices; Enter accepts, n/N cancels, and EOF never installs.
    printf 'Continue? (Y/n) '
    if ! IFS= read -r -n 1 answer; then
        printf '\n'
        warning 'Cancelled (no input)'
        exit 0
    fi
    printf '\n'
    if [[ "$answer" = [nN] ]]; then
        warning 'Cancelled'
        exit 0
    fi
fi

printf '\n'
if [[ -n "$prebuilt" ]]; then
    info "Using prebuilt binary: $prebuilt"
else
    info 'Building release binary...'
    if (( dry_run )); then
        printf 'Would execute: cargo build --release --locked --bin cheatbox\n'
    else
        [[ ! -L "$destination" ]] || fail "refusing to replace symlink: $destination"
        cd -- "$SCRIPT_DIR"
        verbose "Building in $SCRIPT_DIR"
        if (( verbose_output )); then
            cargo build --release --locked --bin cheatbox
        else
            cargo build --release --locked --bin cheatbox --quiet
        fi
        [[ -f "$source_binary" ]] || fail "build did not produce $source_binary"
        success 'Build completed'
    fi
fi

info "Deploying to ${target_display}..."
if (( dry_run )); then
    printf 'Would copy: %s -> %s\n' "$source_binary" "$destination"
else
    [[ ! -L "$destination" ]] || fail "refusing to replace symlink: $destination"
    if [[ ! -d "$target_dir" ]]; then
        verbose "Creating target directory: $target_display"
    fi
    mkdir -p -- "$target_dir"
    # Stage on the destination filesystem; never write through an existing executable.
    staged=''
    trap 'if [[ -n "$staged" ]]; then rm -f -- "$staged"; fi' EXIT
    staged="$(mktemp "$destination.tmp.XXXXXXXX")" || fail "could not stage binary beside $destination"
    verbose "Copying: $source_binary -> $destination"
    cp -- "$source_binary" "$staged" || fail "could not copy binary; previous executable unchanged: $destination"
    if [[ "$platform" = linux ]]; then
        verbose 'Making binary executable'
        chmod +x -- "$staged" || fail "could not make staged binary executable: $staged"
    fi
    [[ ! -L "$destination" ]] || fail "refusing to replace symlink: $destination"
    # Rename replaces a late-arriving destination symlink itself, never its target.
    if ! mv -fT -- "$staged" "$destination"; then
        fail "could not replace $destination; previous executable unchanged (on Windows, close Cheatbox and retry)"
    fi
    staged=''
    success 'Deployment completed'
fi

if [[ "$platform" = linux ]]; then
    # KDE takes window icons and names on Wayland from the desktop entry named after the app id.
    data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
    applications_dir="$data_home/applications"
    icon_destination="$data_home/icons/hicolor/scalable/apps/$APP_ID.svg"
    info 'Installing desktop entries and icon...'
    for entry in "$SCRIPT_DIR"/resources/linux/*.desktop; do
        entry_destination="$applications_dir/$(basename -- "$entry")"
        if (( dry_run )); then
            printf 'Would install: %s -> %s\n' "$entry" "$entry_destination"
        else
            verbose "Installing: $entry_destination"
            mkdir -p -- "$applications_dir"
            content="$(<"$entry")"
            printf '%s\n' "${content//@BINARY@/\"$destination\"}" >"$entry_destination" \
                || fail "could not write desktop entry: $entry_destination"
        fi
    done
    if (( dry_run )); then
        printf 'Would install: %s -> %s\n' "$ICON_SOURCE" "$icon_destination"
    else
        verbose "Installing: $icon_destination"
        mkdir -p -- "$(dirname -- "$icon_destination")"
        cp -- "$SCRIPT_DIR/$ICON_SOURCE" "$icon_destination" || fail "could not install icon: $icon_destination"
        if command -v kbuildsycoca6 >/dev/null 2>&1; then
            verbose 'Refreshing the KDE service cache'
            kbuildsycoca6 >/dev/null 2>&1 || warning 'kbuildsycoca6 failed; KDE picks up the entries after the next login'
        fi
        success 'Desktop entries and icon installed'
    fi
fi

if [[ "$platform" = linux && ":$PATH:" != *":$target_dir:"* ]]; then
    warning "$target_dir is not in your PATH"
    info 'Add this line to your ~/.bashrc or ~/.zshrc:'
    printf '%s\n' '    export PATH="$HOME/.local/bin:$PATH"'
fi

printf '\n'
if (( dry_run )); then
    info 'Dry-run completed (no changes made)'
else
    success "cheatbox successfully published to $target_display"
    info 'You can now run: cheatbox'
    info 'Restart any existing Cheatbox process to use the new executable.'
fi
