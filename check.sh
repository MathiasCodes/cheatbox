#!/usr/bin/env bash
#
# check.sh - Project checks: formatting, lints with warnings denied, tests
#
# Compatibility: Linux (Rust container via rust-check.sh), any system with cargo
# Requirements: bash 4+, cargo with rustfmt and clippy; on Linux also rustup
#               and the MinGW-w64 windres with its gcc (preprocessor)
#
# Usage: check.sh [OPTIONS]
#        Use -h or --help for detailed usage
#
# Version: 1.1.0
# Author: Mathias Koch
# Date: 2026-12-21

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="check.sh"
readonly SCRIPT_VERSION="1.1.0"
readonly WINDOWS_TARGET="x86_64-pc-windows-gnu"

show_help() {
    cat <<EOF
Usage: $SCRIPT_NAME [OPTIONS]

Runs the project checks in the workspace root:
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo clippy --workspace --all-targets --target $WINDOWS_TARGET -- -D warnings
                                                   (Linux only)
  cargo test --workspace

Most of platform::windows is not compiled on Linux, so on Linux clippy also
lints the Windows GNU target. rustup adds the target if it is missing;
build.rs needs x86_64-w64-mingw32-windres and x86_64-w64-mingw32-gcc for it.

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit

Example:
  ~/.claude/skills/rust-docker/scripts/rust-check.sh --windows
EOF
    exit 0
}

show_usage() {
    echo "Usage: $SCRIPT_NAME [-h|--help] [-V|--version]" >&2
    echo "Try '$SCRIPT_NAME --help' for more information." >&2
    exit 2
}

error() {
    echo "Error: $*" >&2
    exit 1
}

for arg in "$@"; do
    case "$arg" in
        -h | --help) show_help ;;
        -V | --version)
            echo "$SCRIPT_NAME $SCRIPT_VERSION"
            exit 0
            ;;
        *) show_usage ;;
    esac
done

command -v cargo >/dev/null 2>&1 || error "cargo not found"
lint_windows=0
if [[ "$(uname -s)" == Linux ]]; then
    lint_windows=1
    command -v rustup >/dev/null 2>&1 || error "rustup not found (needed for the $WINDOWS_TARGET target)"
    for tool in x86_64-w64-mingw32-windres x86_64-w64-mingw32-gcc; do
        command -v "$tool" >/dev/null 2>&1 ||
            error "$tool not found (install MinGW-w64 binutils and gcc, or use rust-check.sh --windows)"
    done
fi
cd "$(dirname "$0")" || error "cannot change to the repository root"

echo "==> format" >&2
cargo fmt --all --check

echo "==> clippy" >&2
cargo clippy --workspace --all-targets -- -D warnings

if ((lint_windows)); then
    echo "==> clippy ($WINDOWS_TARGET)" >&2
    if ! rustup target list --installed | grep -x "$WINDOWS_TARGET" >/dev/null; then
        rustup target add "$WINDOWS_TARGET"
    fi
    cargo clippy --workspace --all-targets --target "$WINDOWS_TARGET" -- -D warnings
fi

echo "==> test" >&2
cargo test --workspace
