#!/usr/bin/env bash
set -euo pipefail

# Build and package portable Linux x86_64 release artifacts for Anakot Native:
#   - dist/anakot-linux-x86_64
#   - dist/anakot-v<ver>-linux-x86_64.tar.gz (contains anakot, install-linux.sh, anakot-logo-256.png, README-LINUX.txt)
#   - dist/SHA256SUMS.txt
#   - dist/latest.json (schema consumed by crates/anakot-updater)

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# Ensure ~/.local/bin (slangc) and ~/.cargo/bin (cargo) are always discoverable.
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"

REPO_OWNER="${ANAKOT_REPO_OWNER:-jackyjky123-ship-it}"
REPO_NAME="${ANAKOT_REPO_NAME:-swichy_studio}"
OUT_DIR="$REPO_ROOT/dist"
SKIP_BUILD=0
VERSION_OVERRIDE="${ANAKOT_RELEASE_VERSION:-}"
NOTES_OVERRIDE="${ANAKOT_RELEASE_NOTES:-}"
NOTES_FILE=""

usage() {
    cat <<'EOF'
Usage: package-linux.sh [OPTIONS]

Build the release `anakot` Linux x86_64 executable and package distributable release
artifacts into dist/.

Options:
  --version <semver>    Override release version (default: workspace version in Cargo.toml).
  --notes-file <path>   Read release notes markdown from file for dist/latest.json.
  --repo-owner <owner>  GitHub repo owner (default: jackyjky123-ship-it).
  --repo-name <name>    GitHub repo name (default: swichy_studio).
  --out-dir <dir>       Output directory (default: ./dist).
  --skip-build          Reuse existing target/release/anakot without running cargo build.
  -h, --help            Show this help message.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version)
            [[ $# -ge 2 ]] || { echo "Error: --version requires a value" >&2; exit 1; }
            VERSION_OVERRIDE="$2"
            shift 2
            ;;
        --notes-file)
            [[ $# -ge 2 ]] || { echo "Error: --notes-file requires a path" >&2; exit 1; }
            NOTES_FILE="$2"
            shift 2
            ;;
        --repo-owner)
            [[ $# -ge 2 ]] || { echo "Error: --repo-owner requires a value" >&2; exit 1; }
            REPO_OWNER="$2"
            shift 2
            ;;
        --repo-name)
            [[ $# -ge 2 ]] || { echo "Error: --repo-name requires a value" >&2; exit 1; }
            REPO_NAME="$2"
            shift 2
            ;;
        --out-dir)
            [[ $# -ge 2 ]] || { echo "Error: --out-dir requires a directory" >&2; exit 1; }
            OUT_DIR="$2"
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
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

detect_workspace_version() {
    awk '
        /^\[workspace\.package\]/ { in_section=1; next }
        /^\[/ { in_section=0 }
        in_section && /^version[[:space:]]*=/ {
            gsub(/^[^"]*"/, "")
            gsub(/".*$/, "")
            print
            exit
        }
    ' "$REPO_ROOT/Cargo.toml"
}

VERSION="${VERSION_OVERRIDE:-$(detect_workspace_version)}"
VERSION="${VERSION#v}"
if [[ -z "$VERSION" ]]; then
    echo "Error: could not determine workspace version from Cargo.toml" >&2
    exit 1
fi
TAG="v${VERSION}"

if [[ -n "$NOTES_FILE" ]]; then
    if [[ ! -f "$NOTES_FILE" ]]; then
        echo "Error: notes file not found: $NOTES_FILE" >&2
        exit 1
    fi
    RELEASE_NOTES="$(cat "$NOTES_FILE")"
elif [[ -n "$NOTES_OVERRIDE" ]]; then
    RELEASE_NOTES="$NOTES_OVERRIDE"
else
    RELEASE_NOTES="Anakot Native ${TAG} for Linux x86_64 — Built-in Model Context Protocol (MCP) server (anakot --mcp), authenticated loopback Live Studio bridge, and one-click desktop AI app integration for Antigravity App, Claude Desktop, ChatGPT Codex, and OpenCode Desktop (with in-app Connect modal, Settings toggle, Welcome button, and CLI commands --mcp-install / --mcp-status). Also includes upgraded timeline clip visuals and fixed-pitch DAW audio waveforms, V1/A1 placement fixes, freeze fixes across dialogs/imports/probes, OpenCode headless CLI & model discovery, per-provider AI Thinking Level selector, AI chat Login/Logout controls, and clipboard image Copy & Paste (Ctrl+V)."
fi

if [[ "$SKIP_BUILD" -eq 0 ]]; then
    if ! command -v slangc >/dev/null 2>&1; then
        echo "Error: slangc not found on PATH (checked ~/.local/bin too)." >&2
        exit 1
    fi
    echo "==> Building release binary (anakot ${TAG})..."
    (cd "$REPO_ROOT" && cargo build --release -p anakot-editor)
fi

BUILT_BIN="$REPO_ROOT/target/release/anakot"
if [[ ! -f "$BUILT_BIN" ]]; then
    echo "Error: release binary not found at $BUILT_BIN" >&2
    exit 1
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_NAME="anakot-${TAG}-linux-x86_64"
PKG_DIR="$STAGE_DIR/$PKG_NAME"
mkdir -p "$OUT_DIR" "$PKG_DIR"

STANDALONE_NAME="anakot-linux-x86_64"
TARBALL_NAME="${PKG_NAME}.tar.gz"
STANDALONE_OUT="$OUT_DIR/$STANDALONE_NAME"
TARBALL_OUT="$OUT_DIR/$TARBALL_NAME"

# Copy release binary and strip debug/unneeded symbols if strip is available.
cp "$BUILT_BIN" "$STANDALONE_OUT"
chmod 0755 "$STANDALONE_OUT"
if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "$STANDALONE_OUT" 2>/dev/null || true
fi

# Populate tarball bundle (anakot, install-linux.sh, README-LINUX.txt).
cp "$STANDALONE_OUT" "$PKG_DIR/anakot"
chmod 0755 "$PKG_DIR/anakot"
cp "$REPO_ROOT/scripts/install-linux.sh" "$PKG_DIR/install-linux.sh"
chmod 0755 "$PKG_DIR/install-linux.sh"
cp "$REPO_ROOT/assets/branding/anakot-logo-256.png" "$PKG_DIR/anakot-logo-256.png"
chmod 0644 "$PKG_DIR/anakot-logo-256.png"

cat > "$PKG_DIR/README-LINUX.txt" <<EOF
Anakot Native ${TAG} (Linux x86_64)
===================================

Quick Start (No Installation Needed)
------------------------------------
1. Run directly from this folder:
     ./anakot
   Or open a specific project folder:
     ./anakot --project /path/to/project

Optional User-Local Install (Recommended for In-App Self-Updates)
-----------------------------------------------------------------
Run:
  ./install-linux.sh

This installs Anakot to ~/.local/bin/anakot (no sudo needed) and adds an
application launcher at ~/.local/share/applications/anakot.desktop plus the
Anakot app icon under ~/.local/share/icons/hicolor/256x256/apps/anakot.png.
Because ~/.local/bin is user-writable, Anakot's in-app self-updater can
verify SHA-256 checksums and atomically upgrade itself in place.

To uninstall later:
  ./install-linux.sh --uninstall

Runtime Requirements
--------------------
- Linux x86_64 with Vulkan (or OpenGL/Wayland/X11) GPU drivers
- GTK 3 runtime library (package libgtk-3-0 on Debian/Ubuntu, gtk3 on Fedora/Arch)
  used by the native Import Files / Import Folder OS picker and project dialogs
- Optional: ffmpeg & ffprobe on PATH for video/audio media import and MP4 export

Quick Install via Terminal
--------------------------
  curl -fsSL https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/latest/download/anakot-linux-x86_64 -o ~/.local/bin/anakot
  chmod +x ~/.local/bin/anakot
  ~/.local/bin/anakot

Project & Releases
------------------
https://github.com/${REPO_OWNER}/${REPO_NAME}
EOF

echo "==> Creating $TARBALL_NAME..."
tar -C "$STAGE_DIR" -czf "$TARBALL_OUT" "$PKG_NAME"

echo "==> Generating SHA256SUMS.txt..."
(
    cd "$OUT_DIR"
    sha256sum "$STANDALONE_NAME" "$TARBALL_NAME" > SHA256SUMS.txt
)

STANDALONE_SHA256="$(sha256sum "$STANDALONE_OUT" | awk '{print $1}')"
STANDALONE_SIZE="$(wc -c < "$STANDALONE_OUT" | tr -d '[:space:]')"
PUBLISHED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
DOWNLOAD_URL="https://github.com/${REPO_OWNER}/${REPO_NAME}/releases/download/${TAG}/${STANDALONE_NAME}"

echo "==> Generating latest.json..."
if command -v python3 >/dev/null 2>&1; then
    VERSION="$VERSION" \
    TAG="$TAG" \
    RELEASE_NOTES="$RELEASE_NOTES" \
    STANDALONE_NAME="$STANDALONE_NAME" \
    DOWNLOAD_URL="$DOWNLOAD_URL" \
    STANDALONE_SHA256="$STANDALONE_SHA256" \
    STANDALONE_SIZE="$STANDALONE_SIZE" \
    PUBLISHED_AT="$PUBLISHED_AT" \
    OUT_JSON="$OUT_DIR/latest.json" \
    python3 - <<'PY'
import json, os

manifest = {
    "version": os.environ["VERSION"],
    "tag": os.environ["TAG"],
    "notes": os.environ["RELEASE_NOTES"],
    "assetName": os.environ["STANDALONE_NAME"],
    "url": os.environ["DOWNLOAD_URL"],
    "sha256": os.environ["STANDALONE_SHA256"],
    "sizeBytes": int(os.environ["STANDALONE_SIZE"]),
    "publishedAt": os.environ["PUBLISHED_AT"],
}
with open(os.environ["OUT_JSON"], "w", encoding="utf-8") as f:
    json.dump(manifest, f, indent=2)
    f.write("\n")
PY
else
    # Fallback pure-shell JSON escape (handles backslashes, quotes, and newlines).
    ESCAPED_NOTES="$(printf '%s' "$RELEASE_NOTES" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e ':a;N;$!ba;s/\n/\\n/g')"
    cat > "$OUT_DIR/latest.json" <<EOF
{
  "version": "${VERSION}",
  "tag": "${TAG}",
  "notes": "${ESCAPED_NOTES}",
  "assetName": "${STANDALONE_NAME}",
  "url": "${DOWNLOAD_URL}",
  "sha256": "${STANDALONE_SHA256}",
  "sizeBytes": ${STANDALONE_SIZE},
  "publishedAt": "${PUBLISHED_AT}"
}
EOF
fi

echo "==> Verifying SHA256SUMS.txt..."
(cd "$OUT_DIR" && sha256sum -c SHA256SUMS.txt)

echo ""
echo "Packaged Anakot Native ${TAG} successfully in ${OUT_DIR}:"
ls -lh "$STANDALONE_OUT" "$TARBALL_OUT" "$OUT_DIR/SHA256SUMS.txt" "$OUT_DIR/latest.json"
