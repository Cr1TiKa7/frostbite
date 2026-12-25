#!/usr/bin/env bash
# Prints the release notes of one version from CHANGELOG.md.
# Only the first match counts: old VODKA versions had the same numbers.
set -euo pipefail
version=$1 commit=$2
notes=$(tr -d '\r' < CHANGELOG.md | awk -v v="$version" '/^## /{on=(!seen && $2==v); if(on) seen=1} on')
[ -n "$notes" ] || { echo "CHANGELOG.md has no section for $version" >&2; exit 1; }
printf '%s\n\n---\nBuilt from commit %s. Licensed GPL-3.0-or-later.\n' "$notes" "$commit"
