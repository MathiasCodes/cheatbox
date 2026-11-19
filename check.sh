#!/usr/bin/env bash
#
# check.sh - Project checks: formatting, lints with warnings denied, tests
#
# Compatibility: Linux (Rust container via rust-check.sh), any system with cargo
# Requirements: bash 4+, cargo with rustfmt and clippy
#
# Usage: check.sh [OPTIONS]
#        Use -h or --help for detailed usage
#
# Version: 1.0.0
# Author: Mathias Koch
# Date: 2026-11-13

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="check.sh"
readonly SCRIPT_VERSION="1.0.0"

show_help() {
    cat <<EOF
Usage: $SCRIPT_NAME [OPTIONS]

Runs the project checks in the workspace root:
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit

Example:
  ~/.claude/skills/rust-docker/scripts/rust-check.sh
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
cd "$(dirname "$0")" || error "cannot change to the repository root"

echo "==> format" >&2
cargo fmt --all --check

echo "==> clippy" >&2
cargo clippy --workspace --all-targets -- -D warnings

echo "==> test" >&2
cargo test --workspace
