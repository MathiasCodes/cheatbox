#!/usr/bin/env bash
#
# render-icon.sh - Renders resources/cheatbox.svg into resources/cheatbox.ico
#
# Compatibility: Linux (Rust container via rust-docker.sh), any system with the tools
# Requirements: bash 4+, rsvg-convert (librsvg2-bin), icotool (icoutils)
#
# Usage: render-icon.sh [OPTIONS]
#        Use -h or --help for detailed usage
#
# Version: 1.0.0
# Author: Mathias Koch
# Date: 2026-11-13

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="render-icon.sh"
readonly SCRIPT_VERSION="1.0.0"
# Sizes stored as uncompressed 32-bit bitmaps, which the window icon decoder
# reads; 256 px is stored as PNG, as Windows expects for that size.
readonly BITMAP_SIZES=(16 20 24 32 40 48 64)
readonly PNG_SIZE=256

show_help() {
    cat <<EOF
Usage: $SCRIPT_NAME [OPTIONS]

Renders resources/cheatbox.svg into resources/cheatbox.ico with the sizes
${BITMAP_SIZES[*]} as 32-bit bitmaps and $PNG_SIZE as PNG.

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit

Example:
  ~/.claude/skills/rust-docker/scripts/rust-docker.sh --mount \\
      --apt "librsvg2-bin icoutils" bash tools/render-icon.sh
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

command -v rsvg-convert >/dev/null 2>&1 || error "rsvg-convert not found (package librsvg2-bin)"
command -v icotool >/dev/null 2>&1 || error "icotool not found (package icoutils)"
cd "$(dirname "$0")/.." || error "cannot change to the repository root"

work_dir="$(mktemp -d)"
trap 'rm -rf -- "$work_dir"' EXIT

pngs=()
for size in "${BITMAP_SIZES[@]}"; do
    rsvg-convert --width "$size" --height "$size" --output "$work_dir/$size.png" resources/cheatbox.svg
    pngs+=("$work_dir/$size.png")
done
rsvg-convert --width "$PNG_SIZE" --height "$PNG_SIZE" --output "$work_dir/$PNG_SIZE.png" resources/cheatbox.svg

icotool --create --output resources/cheatbox.ico "${pngs[@]}" --raw="$work_dir/$PNG_SIZE.png"
echo "Wrote resources/cheatbox.ico" >&2
