#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

usage() {
  echo "Usage: ./scripts/release.sh <patch|minor|major|X.Y.Z>"
  exit 1
}

[[ $# -eq 1 ]] || usage
ARG="$1"

# Ensure clean working tree on main
if [[ -n "$(git status --porcelain)" ]]; then
  echo "Error: working tree has uncommitted changes. Commit or stash them first." >&2
  exit 1
fi

BRANCH="$(git rev-parse --abbrev-ref HEAD)"
if [[ "$BRANCH" != "main" ]]; then
  echo "Error: releases must be cut from 'main' (currently on '$BRANCH')." >&2
  exit 1
fi

CURRENT="$(sed -n 's/^version = "\([0-9]*\.[0-9]*\.[0-9]*\)"/\1/p' Cargo.toml | head -n1)"
IFS='.' read -r MAJ MIN PAT <<< "$CURRENT"

case "$ARG" in
  patch) NEXT="${MAJ}.${MIN}.$((PAT + 1))" ;;
  minor) NEXT="${MAJ}.$((MIN + 1)).0" ;;
  major) NEXT="$((MAJ + 1)).0.0" ;;
  *)
    if [[ "$ARG" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
      NEXT="$ARG"
    else
      usage
    fi
    ;;
esac

TAG="v${NEXT}"
if git rev-parse "$TAG" >/dev/null 2>&1; then
  echo "Error: tag $TAG already exists." >&2
  exit 1
fi

DATE="$(date -u +%Y-%m-%d)"
echo "Preparing release ${CURRENT} -> ${NEXT} (${TAG})..."

# Bump Cargo.toml version
sed -i "0,/^version = \"${CURRENT}\"/s//version = \"${NEXT}\"/" Cargo.toml

# Stamp CHANGELOG.md Unreleased section if present
if grep -q '^## \[Unreleased\]' CHANGELOG.md; then
  python3 - "$NEXT" "$DATE" <<'PY'
import sys
from pathlib import Path

ver, date = sys.argv[1], sys.argv[2]
p = Path("CHANGELOG.md")
txt = p.read_text(encoding="utf-8")
marker = "## [Unreleased]"
if f"## [{ver}]" not in txt:
    txt = txt.replace(marker, f"{marker}\n\n## [{ver}] - {date}", 1)
    p.write_text(txt, encoding="utf-8")
PY
fi

# Refresh Cargo.lock and run full quality gate
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release

git add Cargo.toml Cargo.lock CHANGELOG.md
git commit -m "chore(release): ${TAG}"
git tag -a "$TAG" -m "Release ${TAG}"

echo ""
echo "Release ${TAG} committed and tagged locally!"
echo "Next steps:"
echo "  git push origin main --follow-tags"
echo "  ./scripts/install.sh"
