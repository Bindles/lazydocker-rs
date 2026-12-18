#!/usr/bin/env bash
# Build the pinned Go lazydocker v0.25.2 binary that the parity tests compare against.
# Requires git and Go. Output: $ORACLE_DIR/lazydocker (or lazydocker.exe on Windows).
set -euo pipefail

VERSION="v0.25.2"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ORACLE_DIR="${ORACLE_DIR:-$ROOT/oracle}"
SRC_DIR="$ORACLE_DIR/src"

mkdir -p "$ORACLE_DIR"
if [ ! -d "$SRC_DIR/.git" ]; then
  git clone --depth 1 --branch "$VERSION" https://github.com/jesseduffield/lazydocker.git "$SRC_DIR"
fi

BIN="$ORACLE_DIR/lazydocker"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) BIN="$ORACLE_DIR/lazydocker.exe" ;;
esac

(cd "$SRC_DIR" && go build -ldflags "-s -w -X main.version=v0.25.2 -X main.buildSource=unknown -X main.date=$(date -u +%Y-%m-%dT%H:%M:%SZ) -X main.commit=$(git rev-parse --short HEAD)" -o "$BIN" .)
echo "Oracle built: $BIN"
echo "Run: ORACLE_BIN=\"$BIN\" scripts/run-parity.sh"
