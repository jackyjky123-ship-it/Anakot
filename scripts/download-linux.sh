#!/usr/bin/env bash
set -euo pipefail

# Download the latest Anakot Native Linux x86_64 single-file binary from GitHub
# Releases, verify its SHA-256 checksum from latest.json, and optionally install it
# into ~/.local/bin with a desktop launcher.

REPO_OWNER="${ANAKOT_REPO_OWNER:-jackyjky123-ship-it}"
REPO_NAME="${ANAKOT_REPO_NAME:-swichy_studio}"
RELEASES_BASE="${ANAKOT_RELEASES_BASE:-https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/latest/download}"
OUT_PATH="${ANAKOT_DOWNLOAD_PATH:-$PWD/anakot-linux-x86_64}"
INSTALL=0
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"

usage() {
    cat <<'USAGE'
Usage: download-linux.sh [OPTIONS]

Download the latest Anakot Native Linux x86_64 release binary and verify its
SHA-256 checksum. Uses the public GitHub Releases `latest/download` URLs.

Options:
  --install            Install into ~/.local/bin and create a desktop launcher.
  --out <path>         Where to save the binary (default: ./anakot-linux-x86_64).
  --prefix-bin <dir>   Bin directory used with --install (default: ~/.local/bin).
  -h, --help           Show this help message.
USAGE
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --install)
            INSTALL=1
            shift
            ;;
        --out)
            [[ $# -ge 2 ]] || { echo "Error: --out requires a path" >&2; exit 1; }
            OUT_PATH="$2"
            shift 2
            ;;
        --prefix-bin)
            [[ $# -ge 2 ]] || { echo "Error: --prefix-bin requires a directory" >&2; exit 1; }
            BIN_DIR="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: unknown option '$1'" >&2
            usage >&2
            exit 1
            ;;
    esac
done

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT
MANIFEST="$TMP_DIR/latest.json"
BINARY="$TMP_DIR/anakot"

echo "==> Fetching latest release manifest..."
curl -fsSL "$RELEASES_BASE/latest.json" -o "$MANIFEST"

# Parse URL + checksum (prefer python3, fall back to grep/sed).
if command -v python3 >/dev/null 2>&1; then
    DOWNLOAD_URL="$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["url"])' "$MANIFEST")"
    EXPECTED_SHA256="$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["sha256"])' "$MANIFEST")"
    VERSION="$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d.get("version",""))' "$MANIFEST")"
else
    DOWNLOAD_URL="$(grep -o '"url"[[:space:]]*:[[:space:]]*"[^"]*"' "$MANIFEST" | head -1 | sed 's/.*"\([^"]*\)"$/\1/')"
    EXPECTED_SHA256="$(grep -o '"sha256"[[:space:]]*:[[:space:]]*"[^"]*"' "$MANIFEST" | head -1 | sed 's/.*"\([^"]*\)"$/\1/')"
    VERSION="$(grep -o '"version"[[:space:]]*:[[:space:]]*"[^"]*"' "$MANIFEST" | head -1 | sed 's/.*"\([^"]*\)"$/\1/')"
fi

if [[ -z "$DOWNLOAD_URL" || -z "$EXPECTED_SHA256" ]]; then
    echo "Error: could not parse latest.json" >&2
    exit 1
fi

echo "==> Downloading Anakot ${VERSION:-latest} from $DOWNLOAD_URL..."
curl -fL --retry 3 "$DOWNLOAD_URL" -o "$BINARY"

echo "==> Verifying SHA-256 checksum..."
ACTUAL_SHA256="$(sha256sum "$BINARY" | awk '{print $1}')"
if [[ "$ACTUAL_SHA256" != "$EXPECTED_SHA256" ]]; then
    echo "Error: checksum mismatch (expected $EXPECTED_SHA256, got $ACTUAL_SHA256)" >&2
    exit 1
fi
echo "    Checksum OK: $ACTUAL_SHA256"
chmod 0755 "$BINARY"

if [[ "$INSTALL" -eq 0 ]]; then
    mkdir -p "$(dirname "$OUT_PATH")"
    cp "$BINARY" "$OUT_PATH"
    chmod 0755 "$OUT_PATH"
    echo "Saved $OUT_PATH"
    echo "Run it with: $OUT_PATH"
    exit 0
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -x "$SCRIPT_DIR/install-linux.sh" ]]; then
    "$SCRIPT_DIR/install-linux.sh" --binary "$BINARY" --prefix-bin "$BIN_DIR"
else
    mkdir -p "$BIN_DIR"
    TMP_BIN="$BIN_DIR/.anakot.install.$$.tmp"
    cp "$BINARY" "$TMP_BIN"
    chmod 0755 "$TMP_BIN"
    mv -f "$TMP_BIN" "$BIN_DIR/anakot"
    echo "Installed Anakot binary -> $BIN_DIR/anakot"
fi
