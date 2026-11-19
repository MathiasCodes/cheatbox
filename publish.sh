#!/usr/bin/env bash
# Build and install the native Cheatbox executable for this user.
set -euo pipefail

readonly SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
readonly SCRIPT_VERSION=1.0.0
force=0
dry_run=0
verbose=0

usage() {
    cat <<'EOF'
Usage: ./publish.sh [OPTIONS]
Build cheatbox with cargo build --release --locked --bin cheatbox and install it:
  Linux:            ~/.local/bin/cheatbox
  Windows (Git Bash): %USERPROFILE%\AppData\Local\bin\cheatbox.exe

  -h, --help       Show this help
  -V, --version    Show script version
  -n, --dry-run    Preview without building or writing files
  -f, --force      Skip confirmation
  -v, --verbose    Show build output
EOF
}

fail() { printf 'Error: %s\n' "$*" >&2; exit 1; }

for arg in "$@"; do
    case "$arg" in
        -h|--help) usage; exit 0 ;;
        -V|--version) printf 'publish.sh %s\n' "$SCRIPT_VERSION"; exit 0 ;;
        -n|--dry-run) dry_run=1 ;;
        -f|--force) force=1 ;;
        -v|--verbose) verbose=1 ;;
        *) printf 'Unknown option: %s\n' "$arg" >&2; usage >&2; exit 2 ;;
    esac
done

case "$OSTYPE" in
    linux*)
        [[ -n "${HOME:-}" ]] || fail 'HOME is not set'
        destination="$HOME/.local/bin/cheatbox"
        binary=cheatbox
        ;;
    msys*)
        [[ -n "${USERPROFILE:-}" ]] || fail 'USERPROFILE is not set'
        command -v cygpath >/dev/null 2>&1 || fail 'cygpath is required in Git Bash'
        profile="$(cygpath -u "$USERPROFILE")" || fail 'could not convert USERPROFILE with cygpath'
        [[ -n "$profile" ]] || fail 'cygpath returned an empty profile path'
        destination="$profile/AppData/Local/bin/cheatbox.exe"
        binary=cheatbox.exe
        ;;
    *) fail "unsupported platform: $OSTYPE (use Linux or Windows Git Bash)" ;;
esac
command -v cargo >/dev/null 2>&1 || fail 'cargo is required (install Rust and Cargo)'

# Cargo resolves a relative CARGO_TARGET_DIR from the repository root.
target_dir="${CARGO_TARGET_DIR:-$SCRIPT_DIR/target}"
[[ "$target_dir" = /* ]] || target_dir="$SCRIPT_DIR/$target_dir"
source_binary="$target_dir/release/$binary"

printf 'Build: cargo build --release --locked --bin cheatbox (in %s)\n' "$SCRIPT_DIR"
printf 'Install: %s -> %s\n' "$source_binary" "$destination"
if (( dry_run )); then
    printf 'Dry run: no build or file changes.\n'
    exit 0
fi
if (( ! force )); then
    read -r -p 'Build and install Cheatbox? [y/N] ' answer || exit 1
    [[ "$answer" = [yY] || "$answer" = [yY][eE][sS] ]] || { printf 'Cancelled.\n'; exit 0; }
fi

[[ ! -L "$destination" ]] || fail "refusing to replace symlink: $destination"
cd -- "$SCRIPT_DIR"
if (( verbose )); then
    printf 'Building in %s\n' "$SCRIPT_DIR"
fi
cargo build --release --locked --bin cheatbox
[[ -f "$source_binary" ]] || fail "build did not produce $source_binary"
mkdir -p -- "$(dirname -- "$destination")"
# Stage on the destination filesystem; never write through an existing executable.
staged=''
trap 'if [[ -n "$staged" ]]; then rm -f -- "$staged"; fi' EXIT
staged="$(mktemp "$destination.tmp.XXXXXXXX")" || fail "could not stage binary beside $destination"
cp -- "$source_binary" "$staged" || fail "could not copy binary; previous executable unchanged: $destination"
if [[ "$binary" = cheatbox ]]; then
    chmod +x -- "$staged" || fail "could not make staged binary executable: $staged"
fi
[[ ! -L "$destination" ]] || fail "refusing to replace symlink: $destination"
# Rename replaces a late-arriving destination symlink itself, never its target.
if ! mv -fT -- "$staged" "$destination"; then
    fail "could not replace $destination; previous executable unchanged (on Windows, close Cheatbox and retry)"
fi
staged=''
printf 'Installed: %s\n' "$destination"
printf 'Restart any existing Cheatbox process to use the new executable.\n'
