# Anakot Native Studio

A GPU-native, pure-Rust AI video & motion-graphics editor for Linux (x86_64).
Built on `wgpu`, Slang shaders, and a fast desktop UI with a timeline, live preview,
AI co-editor panel, media bin, and a built-in signed-checksum self-updater.
The interface uses a Catppuccin Mocha purple theme inspired by the Anakot play-mark logo.

## Download for Linux (x86_64)

**[Download the latest Anakot for Linux](https://github.com/jackyjky123-ship-it/swichy_studio/releases/latest)** — download either the single-file binary
(`anakot-linux-x86_64`) or the tarball (`anakot-v*-linux-x86_64.tar.gz`).

### One-line install (terminal)

```bash
mkdir -p ~/.local/bin
curl -fL https://github.com/jackyjky123-ship-it/swichy_studio/releases/latest/download/anakot-linux-x86_64 -o ~/.local/bin/anakot
chmod +x ~/.local/bin/anakot
~/.local/bin/anakot
```

### Recommended install (with desktop launcher + self-updates)

1. Download the latest `anakot-v*-linux-x86_64.tar.gz` from the
   [releases page](https://github.com/jackyjky123-ship-it/swichy_studio/releases/latest).
2. Extract and run the installer (no sudo needed):

```bash
tar -xzf anakot-v*-linux-x86_64.tar.gz
cd anakot-v*-linux-x86_64
./install-linux.sh
```

This installs `~/.local/bin/anakot`, a desktop launcher at
`~/.local/share/applications/anakot.desktop`, and the Anakot icon at
`~/.local/share/icons/hicolor/256x256/apps/anakot.png`. Because `~/.local/bin` is
user-writable, Anakot's in-app updater can verify SHA-256 checksums and atomically
replace the binary in place. The same logo is embedded in the app as the window
icon and on the Welcome and Studio screens.

Or use the helper script from a checkout:

```bash
./scripts/download-linux.sh --install
```

## First launch

Running `anakot` with no arguments opens the **Welcome / Recent Projects** screen:

- **New Project** creates a fresh project folder under `~/Videos/Anakot Projects`.
- **Open Project Folder…** opens an OS folder picker.
- **Recent Projects** lists your previous projects (stored in
  `~/.config/anakot/recent_projects.json`).

Open a project directly into the Studio editor with:

```bash
anakot --project /path/to/project
```

## Connect External AI Apps (MCP)

Use your preferred desktop AI provider app instead of (or alongside) the built-in
chat panel. Anakot includes a built-in stdio MCP server (`anakot --mcp`) that connects
to the running Studio window over an authenticated loopback bridge (or edits projects
directly on disk when the GUI is closed).

**In the app:** click **MCP** in the AI Co-Editor panel header (or Welcome screen /
Header Menu → *Connect AI App (MCP)*) to one-click connect or copy configs for:

- **Antigravity App** (`~/.gemini/config/mcp_config.json`)
- **Claude Desktop** (`~/.config/Claude/claude_desktop_config.json`)
- **ChatGPT Codex** (`~/.codex/config.toml`)
- **OpenCode Desktop** (`~/.config/opencode/opencode.json`)

**From the CLI:**

```bash
anakot --mcp-install all          # or antigravity | claude | codex | opencode
anakot --mcp-status               # check live bridge & client config status
anakot --mcp                      # run MCP stdio server (auto-connects to live GUI)
anakot --mcp --project /path/dir  # pin MCP server to a specific project folder
```

Restart the AI desktop app after connecting so it picks up the `anakot` toolset.

## Studio highlights

- **Settings & Updates** — open Settings from the header gear, Menu (`Ctrl+,`),
  or the Welcome screen. Preferences (guides, Ruler, magnetic snapping, Follow AI,
  MCP Live Bridge, and update checks on launch) persist under `~/.config/anakot/settings.json`.
  Use **Check for Updates** in Settings, the header menu, or the Welcome screen to
  check, download, verify, and install new releases in-app.
- **External AI Apps (MCP)** — click **MCP** in the AI Co-Editor header, Welcome screen,
  or Header Menu (`Connect AI App (MCP)`) to connect **Antigravity App**,
  **Claude Desktop**, **ChatGPT Codex**, or **OpenCode Desktop** directly to Anakot
  using the built-in Model Context Protocol server (`anakot --mcp`). See below for
  CLI commands.
- **Clickable brand logo** — click the Anakot logo in the studio header to return
  to the Welcome / Recent Projects screen at any time.
- **After Effects-style timeline** — crisp cobalt/gold layer color coding, wider
  track headers, quick-add Text/Shape/Effect/Image buttons (`T`/`S`/etc.), a
  preview Ruler measurement tool (`R`), and expandable per-layer keyframe lanes
  for visual and audio properties.
- **Real-time audio engine** — background `ffmpeg` waveform extraction, linked
  audio for video clips, multi-track mixing with mute/solo/volume/pan/fades, and
  live stereo dB meters with PipeWire/PulseAudio/ALSA output.
- **Inspector Visual tab** — Compositing/Transform/Transitions sections, numeric
  pills, stopwatch keyframing, expression toggles, and modifier stack polish.
- **Preview-stage Select Object tool (`O`)** — drag a region over any object on the
  preview stage to identify and select it. It highlights the object, adds a
  `Selected` chip to the AI chat, auto-fills the composer with an edit prompt, and
  sends the exact `SelectedObjectRef` to the AI agent.
- **Relocated timeline toolbar** — Magnet, Keyframes, Pointer, Select Object, Cut,
  Overwrite, Block, and New Track live on the right edge of the preview zone; the
  timeline's left edge is reserved for track headers.
- **Native media import** — Media Bin → `Import Files…` or `Import Folder…` opens a
  real GTK3 file/folder chooser (no path typing required).
- **GPU preview, 29 transitions, visual/audio modifiers, TTS, timer-based in-app
  self-updater**, and a persistent project workspace (`project.json`,
  `motion/*.motion.json`, `assets/`).

## Runtime requirements

- Linux x86_64 with Vulkan drivers (or X11/Wayland + OpenGL fallback)
- GTK 3 runtime for native file/folder dialogs (`libgtk-3-0` on Debian/Ubuntu,
  `gtk3` on Fedora/Arch)
- Optional: `ffmpeg` / `ffprobe` on `PATH` for media probing, waveform extraction,
  and MP4 export

On Debian/Ubuntu:

```bash
sudo apt-get install -y libgtk-3-0 libvulkan1 libx11-6 libxcursor1 libxi6 \
  libxrandr2 libxkbcommon0 libwayland-client0 ffmpeg
```

On Fedora:

```bash
sudo dnf install -y gtk3 vulkan-loader libX11 libXcursor libXi libXrandr \
  libxkbcommon wayland ffmpeg
```

## Build from source

Build prerequisites (Ubuntu/Debian):

```bash
sudo apt-get install -y pkg-config libvulkan-dev mesa-vulkan-drivers \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libxkbcommon-dev \
  libwayland-dev libgtk-3-dev ffmpeg
```

Install Khronos Slang (`slangc`) from
<https://github.com/shader-slang/slang/releases>, then:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p anakot-editor
./scripts/package-linux.sh
```

Packaging outputs to `dist/`:

- `anakot-linux-x86_64` — portable single-file executable
- `anakot-v<version>-linux-x86_64.tar.gz` — binary + `install-linux.sh` + app icon + README
- `SHA256SUMS.txt` — checksums for both artifacts
- `latest.json` — manifest consumed by the in-app self-updater

## Releases & self-updates

Releases are built and published by
`.github/workflows/release-linux.yml` on `v*` tags (or manual
`workflow_dispatch` with an optional tag). The app checks
`https://github.com/jackyjky123-ship-it/swichy_studio/releases/latest` by default;
set `ANAKOT_UPDATE_URL` to point at a custom `latest.json` or Releases API
endpoint for local testing.
