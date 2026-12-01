#!/usr/bin/env bash
#
# reserve-release-tag.sh - Create a release tag at a commit, never moving one
#
# Compatibility: GitHub Actions runners (Linux, Windows Git Bash)
# Requirements: bash 4+, gh (authenticated with GH_TOKEN)
#
# Usage: reserve-release-tag.sh [OPTIONS] TAG COMMIT
#        Use -h or --help for detailed usage
#
# Version: 1.0.0
# Author: Mathias Koch
# Date: 2026-12-01

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="reserve-release-tag.sh"
readonly SCRIPT_VERSION="1.0.0"

show_help() {
    cat <<EOF
Usage: $SCRIPT_NAME [OPTIONS] TAG COMMIT

Creates the lightweight tag TAG at COMMIT through the GitHub API. The API
refuses an existing name, so a tag is never moved or overwritten.

Environment:
  GH_REPO   Repository as owner/name
  GH_TOKEN  Token with permission to write contents

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit

Example:
  GH_REPO=MathiasCodes/cheatbox-rust .github/scripts/$SCRIPT_NAME v0.2.0 "\$GITHUB_SHA"
EOF
    exit 0
}

show_usage() {
    echo "Usage: $SCRIPT_NAME [-h|--help] [-V|--version] TAG COMMIT" >&2
    echo "Try '$SCRIPT_NAME --help' for more information." >&2
    exit 2
}

error() {
    echo "Error: $*" >&2
    exit 1
}

case "${1:-}" in
    -h | --help) show_help ;;
    -V | --version)
        echo "$SCRIPT_NAME $SCRIPT_VERSION"
        exit 0
        ;;
esac
[[ $# -eq 2 && -n "$1" && -n "$2" && "$1" != -* ]] || show_usage
tag="$1"
commit="$2"

command -v gh >/dev/null 2>&1 || error "gh not found"
[[ -n "${GH_REPO:-}" ]] || error "GH_REPO is not set"

if ! gh api --method POST "repos/$GH_REPO/git/refs" -f "ref=refs/tags/$tag" -f "sha=$commit" >/dev/null; then
    error "could not create tag $tag at $commit; it may have been created concurrently, no existing tag was changed"
fi
echo "Created tag $tag at $commit"
