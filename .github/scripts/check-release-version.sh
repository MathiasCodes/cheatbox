#!/usr/bin/env bash
#
# check-release-version.sh - Check that Cargo.toml has a new release version
#
# Compatibility: GitHub Actions runners (Linux, Windows Git Bash)
# Requirements: bash 4+, git, gh (authenticated with GH_TOKEN), sort -V
#
# Usage: check-release-version.sh [OPTIONS]
#        Use -h or --help for detailed usage
#
# Version: 1.0.1
# Author: Mathias Koch
# Date: 2026-12-01

set -Eeuo pipefail
IFS=$'\n\t'

readonly SCRIPT_NAME="check-release-version.sh"
readonly SCRIPT_VERSION="1.0.1"

show_help() {
    cat <<EOF
Usage: $SCRIPT_NAME [OPTIONS]

Run in the repository root. Checks that the package version in Cargo.toml
  - has the form X.Y.Z and matches the cheatbox entry in Cargo.lock,
  - has no tag v<version> and no GitHub release yet,
  - is higher than the highest existing tag vX.Y.Z.
Prints the version and tag and, in GitHub Actions, writes them as the step
outputs "version" and "tag".

Environment:
  GH_REPO   Repository as owner/name, for the release lookup
  GH_TOKEN  Token for gh

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit

Example:
  GH_REPO=MathiasCodes/cheatbox-rust .github/scripts/$SCRIPT_NAME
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

# Prints the value of the first `version = "..."` line of a TOML text.
# $1: TOML text
first_version() {
    printf '%s\n' "$1" | sed -n '0,/^version = /s/^version = "\([^"]*\)".*/\1/p'
}

# Fails unless the GitHub release for a tag is absent (HTTP 404).
# $1: tag
assert_release_absent() {
    local response status http_status
    set +e
    response="$(gh api --include "repos/$GH_REPO/releases/tags/$1" 2>&1)"
    status=$?
    set -e
    [[ $status -ne 0 ]] || error "release $1 already exists"
    http_status="$(printf '%s\n' "$response" |
        awk '/^HTTP\/[0-9.]+[[:space:]]+[0-9]{3}/ { code = $2 } END { print code }')"
    [[ "$http_status" == 404 ]] ||
        error "could not establish that release $1 is absent (gh exited $status): $response"
    return 0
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

for tool in git gh sed awk sort tr; do
    command -v "$tool" >/dev/null 2>&1 || error "$tool not found"
done
[[ -n "${GH_REPO:-}" ]] || error "GH_REPO is not set"
[[ -f Cargo.toml && -f Cargo.lock ]] || error "run in the repository root"

# Line endings depend on the checkout; compare without carriage returns.
version="$(first_version "$(tr -d '\r' <Cargo.toml)")"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || error "Cargo.toml version is not X.Y.Z: '$version'"
tag="v$version"

# awk reads the file itself: exiting early in a pipe would break the writer.
lock_version="$(awk '
    { sub(/\r$/, "") }
    /^\[\[package\]\]$/ { in_cheatbox = 0 }
    /^name = "cheatbox"$/ { in_cheatbox = 1; next }
    in_cheatbox && /^version = / { gsub(/^version = "|"$/, ""); print; exit }' Cargo.lock)"
[[ "$lock_version" == "$version" ]] ||
    error "Cargo.lock has cheatbox version '$lock_version', Cargo.toml has $version; build once to update it"

remote_tags="$(git ls-remote --refs --tags origin)" || error "could not list the remote tags"
release_tags="$(printf '%s\n' "$remote_tags" |
    sed -n 's|^[0-9a-f]*[[:space:]]*refs/tags/\(v[0-9]*\.[0-9]*\.[0-9]*\)$|\1|p')"
if printf '%s\n' "$remote_tags" | awk -v ref="refs/tags/$tag" '$2 == ref { found = 1 } END { exit !found }'; then
    error "tag $tag already exists; increase the version in Cargo.toml"
fi
highest="$(printf '%s\n' "$release_tags" | sed '/^$/d' | sort -V | tail -n 1)"
if [[ -n "$highest" ]]; then
    newest="$(printf '%s\n%s\n' "$highest" "$tag" | sort -V | tail -n 1)"
    [[ "$newest" == "$tag" ]] || error "version $version is not higher than the latest release tag $highest"
fi
assert_release_absent "$tag"

echo "version=$version"
echo "tag=$tag"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
    printf 'version=%s\ntag=%s\n' "$version" "$tag" >>"$GITHUB_OUTPUT"
fi
