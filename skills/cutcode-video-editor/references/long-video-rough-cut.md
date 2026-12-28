# Long-Video Rough-Cut Skill — anakot

Use this fast workflow whenever raw footage is **longer than 2 minutes**
(especially 10–60 minute screen recordings, tutorials, interviews, or
talking-head takes) and the user asks for a rough cut, highlight edit, or
condensed version (for example, cutting a 30-minute recording down to 2–5
minutes).

## 1. Hard speed & token-budget guardrails (non-negotiable)

Long videos will stall a run for 20–40 minutes if you decode every frame or
flood your context with dozens of images. Obey these limits strictly:

- **NEVER** decode every frame of a long video with `ffmpeg -vf "select='gt(scene,...)'"` without `-skip_frame nokey`.
- **NEVER** write multi-pass Python `cv2.VideoCapture` frame loops over a long recording.
- **NEVER** `pip install` packages or run OCR (`rapidocr`, `tesseract`, `paddleocr`) over video frames.
- **NEVER** read more than **8 images total** into context (loading 30–60 JPEGs bloats context past 100k tokens and makes every turn take 30+ seconds).
- **Target completion time:** inspect the footage in **1–2 shell calls (<20 seconds)**, plan the selects, write `project.json` atomically, and finish promptly.

## 2. Fast two-step footage scan (<20 seconds for 30+ min video)

### Step A — Keyframe-only contact sheets (2–4 sheets max) + audio silence map

Pick a sampling interval `STEP` so the entire video fits into **40–80 tiles**
(`2–4` sheets of `5x4` = 20 tiles each):

- 5 min video (`300s`): `fps=1/6` (~50 tiles → 3 sheets)
- 15 min video (`900s`): `fps=1/15` (~60 tiles → 3 sheets)
- 30 min video (`1800s`): `fps=1/30` (~60 tiles → 3 sheets)
- 60 min video (`3600s`): `fps=1/60` (~60 tiles → 3 sheets)

Run ONE fast shell command using **`-skip_frame nokey`** (decodes keyframes
only — typically 10–30× faster than full decoding) plus fast audio
`silencedetect`:

```bash
V="assets/b-cut/your-recording.mp4"
OUT="/tmp/anakot-scan"
mkdir -p "$OUT"
rm -f "$OUT"/sheet_*.jpg "$OUT"/silence.txt

# 1. Keyframe-only contact sheets (adjust fps=1/30 based on duration)
ffmpeg -hide_banner -loglevel error -skip_frame nokey -i "$V" \
  -vf "fps=1/30,scale=320:-1,tile=5x4" -q:v 5 "$OUT/sheet_%02d.jpg"

# 2. Fast audio silence detection (non-silent spans = playback or speech)
ffmpeg -hide_banner -nostats -i "$V" \
  -af "silencedetect=noise=-35dB:d=1.5" -vn -f null - 2>&1 \
  | grep -E 'silence_(start|end)' > "$OUT/silence.txt"

ls -lh "$OUT"/sheet_*.jpg
head -n 30 "$OUT/silence.txt"
```

Read ONLY the **2–4 generated `sheet_*.jpg` files** in parallel. Because each
tile sits at a known step (`tile_index * STEP` seconds), you can map the entire
30-minute narrative arc in a single turn.

### Step B — Optional instant boundary check (1–4 frames max)

Only if you need to confirm exact in/out cut points (for example, skipping an
OBS window, desktop wallpaper, or loading screen), use **fast input seeking
(`-ss` BEFORE `-i`)** to grab a tiny verification strip (under 2 seconds):

```bash
for t in 6 44 1224 1850 1882; do
  ffmpeg -hide_banner -loglevel error -y -ss "$t" -i "$V" \
    -frames:v 1 -vf "scale=480:-1" -q:v 4 "$OUT/check_${t}.jpg"
done
ffmpeg -hide_banner -loglevel error -y \
  -i "$OUT/check_6.jpg" -i "$OUT/check_44.jpg" -i "$OUT/check_1224.jpg" \
  -i "$OUT/check_1850.jpg" -i "$OUT/check_1882.jpg" \
  -filter_complex "hstack=inputs=5" "$OUT/check_strip.jpg"
```

Read ONLY that **one combined `check_strip.jpg`** instead of reading 5–20
separate files.

## 3. Building the rough cut in `project.json`

1. **Hit the requested target duration** (e.g., 3 minutes = `180.0s`, or 10–15%
   of a 30-minute recording when no length is given).
2. **Tell a complete story arc:**
   - **Hook (0–15s):** Open immediately on motion, the result, or the sharpest
     visual beat — cut out OBS start/stop windows, blank frames, and dead air.
   - **Process beats (middle):** Keep only active editing/action windows
     (5–20s per select). Drop long pauses, waiting for AI/builds, repeated
     scrolls, and off-topic tabs/wallpapers.
   - **Reveal & Outro (final 20–35s):** Show the finished result / final
     playback and cut cleanly before recording-stop clutter.
3. **Clean timeline hygiene:**
   - Preserve the existing primary clip's `id` on Cut 01; assign unique ids
     (`clip-cut-02`, `clip-cut-03`, …) to the rest.
   - Keep selects contiguous on `track-acut` (`kind: "a_cut"`,
     `stripType: "movie"`), with `sourceIn + duration <= sourceDuration`.
   - Add subtle `fadeIn: 0.05` and `fadeOut: 0.05` on every cut to eliminate
     audio clicks.
   - Add 3–6 `markers[]` naming the main story chapters (`Hook`, `Setup`,
     `AI Edit`, `Reveal`, `Outro`) so the user can review and refine quickly.
   - Write `project.json` atomically (sibling `.tmp` + rename).

## 4. Voiceover / TTS rule for rough cuts

- If the user asked for a **rough cut** (or cut-down to a target duration),
  deliver the clean video cut first — do **not** burn 4–10 minutes generating a
  dozen voiceover clips unless voiceover was explicitly requested.
- When voiceover **is** requested alongside a rough cut, consolidate narration
  into **1–3 `--text-file` calls** to `"$ANAKOT_CLI_BIN" --tts-cli` instead of
  10+ tiny per-sentence calls (free-tier Gemini TTS is limited to ~3 requests
  per minute, and `--tts-cli` already chunks long scripts automatically).
