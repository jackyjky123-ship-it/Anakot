#!/usr/bin/env bash
set -euo pipefail

# Optional Linux user-local installer for Anakot Native.
# Installs `anakot` into ~/.local/bin/anakot (no sudo required, so in-app self-updates
# can atomically replace the executable in place) and creates a desktop app launcher.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_DIR/applications"
DESKTOP_FILE="$APP_DIR/anakot.desktop"
ICON_DIR="$DATA_DIR/icons/hicolor/256x256/apps"
ICON_FILE="$ICON_DIR/anakot.png"
BINARY_SOURCE=""
INSTALL_DESKTOP=1
UNINSTALL=0

usage() {
    cat <<'EOF'
Usage: install-linux.sh [OPTIONS]

Install Anakot Native for the current Linux user (no sudo required).

Options:
  --binary <path>      Path to the `anakot` executable to install.
                       Defaults to ./anakot next to this script, dist/anakot-linux-x86_64,
                       or target/release/anakot.
  --prefix-bin <dir>   Target bin directory (default: ~/.local/bin).
  --no-desktop         Skip installing the ~/.local/share/applications/anakot.desktop launcher.
  --uninstall          Remove the installed Anakot binary, desktop launcher, and app icon.
  -h, --help           Show this help message.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --binary)
            [[ $# -ge 2 ]] || { echo "Error: --binary requires a path" >&2; exit 1; }
            BINARY_SOURCE="$2"
            shift 2
            ;;
        --prefix-bin)
            [[ $# -ge 2 ]] || { echo "Error: --prefix-bin requires a directory" >&2; exit 1; }
            BIN_DIR="$2"
            shift 2
            ;;
        --no-desktop)
            INSTALL_DESKTOP=0
            shift
            ;;
        --uninstall)
            UNINSTALL=1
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

TARGET_BIN="$BIN_DIR/anakot"

if [[ "$UNINSTALL" -eq 1 ]]; then
    rm -f "$TARGET_BIN" "$DESKTOP_FILE" "$ICON_FILE"
    echo "Removed Anakot from $TARGET_BIN, $DESKTOP_FILE, and $ICON_FILE."
    exit 0
fi

if [[ -z "$BINARY_SOURCE" ]]; then
    for candidate in \
        "$SCRIPT_DIR/anakot" \
        "$SCRIPT_DIR/anakot-linux-x86_64" \
        "$SCRIPT_DIR/../dist/anakot-linux-x86_64" \
        "$SCRIPT_DIR/../target/release/anakot"
    do
        if [[ -f "$candidate" ]]; then
            BINARY_SOURCE="$candidate"
            break
        fi
    done
fi

if [[ -z "$BINARY_SOURCE" || ! -f "$BINARY_SOURCE" ]]; then
    echo "Error: could not locate Anakot binary. Pass --binary <path>." >&2
    exit 1
fi

mkdir -p "$BIN_DIR"

# Stage + chmod + atomic rename avoids ETXTBSY if Anakot is currently running.
TMP_BIN="$BIN_DIR/.anakot.install.$$.tmp"
trap 'rm -f "$TMP_BIN"' EXIT
cp "$BINARY_SOURCE" "$TMP_BIN"
chmod 0755 "$TMP_BIN"
mv -f "$TMP_BIN" "$TARGET_BIN"
trap - EXIT

echo "Installed Anakot binary -> $TARGET_BIN"

# Best-effort runtime dependency check (does not fail installation).
if command -v ldd >/dev/null 2>&1; then
    MISSING_LIBS="$(ldd "$TARGET_BIN" 2>/dev/null | awk '/not found/ {print $1}' | tr '\n' ' ')"
    if [[ -n "$MISSING_LIBS" ]]; then
        echo "Warning: missing runtime libraries: $MISSING_LIBS" >&2
        echo "On Debian/Ubuntu install them with:" >&2
        echo "  sudo apt-get install -y libgtk-3-0 libvulkan1 libx11-6 libxcursor1 libxi6 libxrandr2 libxkbcommon0 libwayland-client0 ffmpeg" >&2
        echo "On Fedora: sudo dnf install -y gtk3 vulkan-loader libX11 libXcursor libXi libXrandr libxkbcommon wayland ffmpeg" >&2
    fi
fi

escape_desktop_exec_arg() {
    local raw="$1"
    raw="${raw//\\/\\\\}"
    raw="${raw//\"/\\\"}"
    raw="${raw//\$/\\\$}"
    raw="${raw//\`/\\\`}"
    raw="${raw//%/%%}"
    printf '"%s"' "$raw"
}

if [[ "$INSTALL_DESKTOP" -eq 1 ]]; then
    mkdir -p "$APP_DIR"
    ICON_SOURCE=""
    for candidate in \
        "$SCRIPT_DIR/anakot-logo-256.png" \
        "$SCRIPT_DIR/anakot.png" \
        "$SCRIPT_DIR/assets/branding/anakot-logo-256.png" \
        "$SCRIPT_DIR/../assets/branding/anakot-logo-256.png"
    do
        if [[ -f "$candidate" ]]; then
            ICON_SOURCE="$candidate"
            break
        fi
    done
    if [[ -n "$ICON_SOURCE" ]]; then
        mkdir -p "$ICON_DIR"
        cp "$ICON_SOURCE" "$ICON_FILE"
        chmod 0644 "$ICON_FILE"
        DESKTOP_ICON="Icon=anakot"
        echo "Installed app icon -> $ICON_FILE"
    else
        DESKTOP_ICON="Icon=applications-multimedia"
    fi
    EXEC_QUOTED="$(escape_desktop_exec_arg "$TARGET_BIN")"
    cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=Anakot
GenericName=AI Video Editor
Comment=GPU-native AI video & motion graphics editor
Exec=${EXEC_QUOTED} %U
Terminal=false
${DESKTOP_ICON}
Categories=AudioVideo;Video;AudioVideoEditing;
StartupNotify=true
StartupWMClass=anakot
EOF
    chmod 0644 "$DESKTOP_FILE"
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -q -t "$DATA_DIR/icons/hicolor" >/dev/null 2>&1 || true
    fi
    echo "Installed desktop launcher -> $DESKTOP_FILE"
fi

case ":${PATH}:" in
    *":${BIN_DIR}:"*)
        echo "Ready! Launch Anakot by running: anakot"
        ;;
    *)
        echo ""
        echo "Note: $BIN_DIR is not currently in your PATH."
        echo "Add it with:"
        echo "  export PATH=\"$BIN_DIR:\$PATH\""
        echo "Or launch directly via: $TARGET_BIN"
        ;;
esac
