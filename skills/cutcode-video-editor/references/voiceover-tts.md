# AI Voiceover Generation (Zero-Leak Gemini 3.8 TTS) — anakot

Use this reference whenever the user asks you to generate speech, narration,
dubbing, or voiceovers and place them onto the timeline.

## 1. Zero-leak credential rule (non-negotiable)

Anakot isolates the user's Gemini API key inside the desktop binary so AI
agents can generate voiceovers without ever touching credentials:

- **NEVER** read `~/.config/anakot/secrets.json` (or `ANAKOT_CONFIG_DIR/secrets.json`).
- **NEVER** inspect, print, log, or echo `GEMINI_API_KEY` (via `env`, `printenv`, `echo`, shell scripts, or files).
- **NEVER** pass `--api-key`, `--key`, or `-k` to the CLI — those flags are rejected with a security error.
- **NEVER** write any API key (raw or masked) into `project.json`, `motion/*.ts`, `.ai-editor/` files, or chat replies.
- Always invoke `"$ANAKOT_CLI_BIN" --tts-cli`, which resolves the key internally in Rust memory and scrubs any credential substring from all outputs and errors.

## 2. Check TTS readiness first

Check `## Voiceover / Gemini TTS` in `.ai-editor/CONTEXT.md` (`Configured: yes`
or `Configured: no`), or verify live via:

```bash
"$ANAKOT_CLI_BIN" --tts-cli --status
```

Response (single-line JSON — boolean status only, never raw or masked keys):

```json
{"ok":true,"configured":true,"source":"secrets_file"}
```

Possible `source` values: `"secrets_file"`, `"env"`, or `"none"`.

If `configured` is `false` (or synthesis returns `"Gemini API key not configured"`):
1. Do **not** search disk or environment variables for keys.
2. Tell the user clearly: open **Voice → Speech** (Speech settings) in anakot,
   save their Gemini API key, and ask you to retry.

## 3. CLI invocation reference

```bash
# Short narration (English / single-line)
"$ANAKOT_CLI_BIN" --tts-cli \
  --project-root . \
  --voice Charon \
  --model gemini-3.8-flash-lite-tts \
  --style "warm, conversational documentary narrator" \
  --text "Most creators lose viewers in the first three seconds. <short pause> Here is how to fix it."

# Long, multi-line, or Khmer/Unicode narration (UTF-8 file — recommended)
"$ANAKOT_CLI_BIN" --tts-cli \
  --project-root . \
  --voice Charon \
  --model gemini-3.8-flash-lite-tts \
  --style "calm, clear explainer" \
  --text-file .ai-editor/vo-script.txt
```

### Supported flags

| Flag | Default | Notes |
| :--- | :--- | :--- |
| `--status` | — | Prints `{"ok":true,"configured":bool,"source":"..."}` and exits `0`. |
| `--project-root <dir>` | `.` | Project directory (resolved relative to CWD). Writes audio to `<project-root>/.cache/tts/<sha256>.wav`. |
| `--text <string>` | — | Inline narration string. Mutually exclusive with `--text-file`. |
| `--text-file <path>` | — | UTF-8 text file (UTF-8 BOM stripped automatically). Preferred for long, multi-line, quoted, or Khmer/non-ASCII scripts. |
| `--voice <name>` | `Kore` | Case-insensitive: `Kore`, `Puck`, `Charon`, `Fenrir`, `Aoede`, `Leda`, `Orus`, `Zephyr`. |
| `--model <id>` | `gemini-3.8-flash-lite-tts` | `gemini-3.8-flash-lite-tts` (fast, default) or `gemini-3.8-flash-tts` (richer expressiveness). |
| `--style <string>` | none | Optional delivery instruction sent via `speech_metadata.style` (tone, pacing, energy). |

### Voice guide

- `Charon` — grounded, authoritative documentary/tech narrator
- `Kore` — crisp, clear, balanced presenter (default)
- `Aoede` — bright, articulate explainer
- `Puck` — upbeat, energetic, conversational
- `Zephyr` — light, friendly, modern
- `Fenrir` — deep, bold, trailer/dramatic emphasis
- `Leda` — warm, gentle, calm storytelling
- `Orus` — steady, formal broadcast delivery

### JSON output contract

Success (exit code `0`, single line on stdout):

```json
{
  "ok": true,
  "audioPath": "/abs/path/to/project/.cache/tts/<sha256>.wav",
  "relativePath": ".cache/tts/<sha256>.wav",
  "durationSec": 6.42,
  "waveformPeaks": [0.04, 0.31, 0.78],
  "cached": false,
  "chunksCount": 1,
  "model": "gemini-3.8-flash-lite-tts",
  "voice": "Charon"
}
```

Failure (exit code `1`, single line on stdout):

```json
{"ok":false,"error":"..."}
```

Pipeline facts:
- **Deterministic SHA-256 cache:** identical `(model, voice, style, text)` returns immediately with `"cached": true` and uses zero API quota.
- **Automatic chunking & WAV stitching:** scripts longer than 1,200 characters split on sentence boundaries (including Khmer `។`/`៕`, CJK `。`, and newlines), synthesize per chunk, and stitch into a single 24 kHz mono WAV with 200 normalized `waveformPeaks`.
- **Rate limits (`RATE_LIMITED:<sec>:<msg>`):** respect the retry delay, avoid tight retry loops, and inform the user if their free-tier daily quota is exhausted.

## 4. Preparing clean narration text

Before calling `--tts-cli`, clean the script so the voice never reads syntax
aloud:

- **Strip Markdown formatting:** remove `#` headings, `**bold**`, `*italics*`,
  `` `inline code` ``, fenced code blocks, bullet markers (`-`, `*`, `1.`),
  horizontal rules, and table pipes. Convert `[label](url)` to `label`.
- **Strip stage directions:** remove non-spoken cues like `[CUT TO B-ROLL]`,
  `[SFX: whoosh]`, `(0:05)`, or `SCENE 1:` unless meant to be spoken.
- **Normalize symbols:** expand raw URLs, slashes, or awkward abbreviations into
  natural spoken words (e.g. `w/o` → `without`, `2x` → `two times`).
- **Keep clean punctuation:** use periods, commas, and question marks for natural
  breathing and cadence.

## 5. Khmer & multilingual guidance

- Gemini 3.8 TTS **auto-detects** Khmer, English, Thai, Japanese, and 130+
  languages — do **not** invent a `--language` flag.
- **Always use `--text-file`** with UTF-8 encoding (e.g. `.ai-editor/vo-script.txt`)
  for Khmer or multilingual scripts so shell quoting never corrupts Unicode.
- Use proper Khmer sentence endings (`។` and `៕`) so scripts over 1,200
  characters split cleanly on sentence boundaries.
- Describe the delivery in `--style` cleanly (e.g.
  `--style "warm, clear, natural Khmer documentary narration at a steady pace"`).

## 6. Inline vocal tags & `--style`

Supported inline vocal tags (preserved atomically across chunks):

- `<short pause>` — brief natural beat between clauses or before a reveal
- `<laugh>` — light natural chuckle
- `<sigh>` — gentle exhale for reflective beats
- `<gasp>` — brief surprised intake

Guidelines:
- Use tags sparingly (1–2 per paragraph max) so delivery stays natural.
- Use `--style` for global tone, pacing, and persona rather than repeating
  stage directions inside the script.

## 7. Placing the voiceover onto the timeline

1. Choose an **unlocked** `voice` track (usually `track-voice` with
   `kind: "voice"`). Never edit locked tracks or clips unless explicitly asked.
   If all voice tracks are locked or busy at that time range, add a new track
   (`kind: "voice"`, unique `id`, next available `channel`).
2. Add a clip using the exact `relativePath`, `durationSec`, and `waveformPeaks`
   returned by `--tts-cli`:

```json
{
  "id": "clip-vo-intro",
  "trackId": "track-voice",
  "kind": "voice",
  "stripType": "sound",
  "name": "VO — Intro Hook",
  "timelineStart": 0,
  "duration": 6.42,
  "sourcePath": ".cache/tts/<sha256>.wav",
  "sourceIn": 0,
  "sourceDuration": 6.42,
  "volume": 1,
  "muted": false,
  "fadeIn": 0.05,
  "fadeOut": 0.08,
  "waveformPeaks": [0.04, 0.31, 0.78],
  "transform": { "x": 0, "y": 0, "scale": 1, "rotation": 0, "opacity": 1 },
  "color": "#F43F5E",
  "notes": "Generated with Charon (gemini-3.8-flash-lite-tts)"
}
```

- Always store **`relativePath`** (`.cache/tts/<sha256>.wav`) in `sourcePath`,
  not an absolute OS path, so the project stays portable.
- Add subtle `fadeIn` (`0.03`–`0.08`s) and `fadeOut` (`0.05`–`0.12`s) to prevent
  clicks at clip edges.
- Write `project.json` atomically (write sibling temp file, then rename).
- Remove temporary script files (e.g. `.ai-editor/vo-script.txt`) once done so
  the workspace stays clean.

## 8. Syncing captions, B-roll, and music to spoken duration

- **Synthesize first, time visuals second.** Never guess spoken duration before
  running `--tts-cli`; read the returned `durationSec` and size B-roll cuts,
  titles, and captions to match the actual audio.
- **Batch calls to avoid free-tier rate limits (3 RPM):** Free-tier Gemini TTS
  allows roughly **3 requests per minute**. Do **not** fire 10–15 tiny
  per-sentence `--tts-cli` calls (each retry costs 20–60s). Instead, combine
  narration into **1–3 consolidated `--text-file` calls** (e.g. Intro, Body,
  Outro — `--tts-cli` already chunks scripts >1,200 chars internally) and use
  `<short pause>` between beats. For a rough cut of long footage, deliver the
  video cuts first unless the user explicitly asked for voiceover.
- **Balance voice and music:** keep voice at `volume: 1`; duck or lower
  background music tracks under speech (`0.15`–`0.30`) with short audio fades.
- **Pair with J-cuts / L-cuts:** let the voiceover lead or trail visual cuts by
  `0.2`–`0.5`s for smooth editorial pacing, and swap B-roll or motion graphics
  every 3–5 seconds during narration.
