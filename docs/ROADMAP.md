# Roadmap

Stage 1 (reading), distribution v2 (version 0.0.2: bundled prebuilt
libraries, offline hermetic builds), stage 2 (editing, version 0.0.3), stage 3
(writing: the encoders in version 0.1.0, tag writing in 0.2.0) and stage 5
(publishing) are done. The rulings behind them are in
[DECISIONS.md](DECISIONS.md). Each stage ends in a working state, with tests
green on every CI target.

## Stages

### Stage 2: Editing (done, 0.0.3)

`trim`, `concat` with crossfades, `gain`, `normalize`, `fadeIn`/`fadeOut`,
`resample`, `toMono`/`toStereo`, `trimSilence`, `detectSilence` and `mix`, as a
lazy pipeline that runs in one native call, plus WAV writing (E-A to E-H in
DECISIONS). The benchmark package has resampling, editing and WAV encoding
rows.

Follow-ups left for later: loudness normalization (`normalizeLoudness`, LUFS),
`reverse`, `pad`, channel selection, and streaming edits for large files
(stage 4).

### Stage 3: Writing (done, 0.1.0 and 0.2.0)

**Encoders (done, 0.1.0).** FLAC (libflac-rs) and Opus (opus-pure, in Ogg
or CAF) with `encode` and `saveAs`, an `AudioOutput` for the settings, voice and
music presets, and Opus in CAF for iPhone (W-A to W-H in DECISIONS). Error code
7 is `EncodingError`; ABI version 3.

**Tag writing (done, 0.2.0).** `encode` and `saveAs` take `tags` and `cover`;
`Frustbite.writeTags` retags bytes (the web included) and
`Frustbite.writeTagsToFile` retags a file into a new one (`to:`) or in place
(`inPlace: true`, through a temporary file renamed over the original, so a
failure never damages the user's data). MP3, AAC, MP4/M4A, FLAC, Ogg, WAV and
Opus in CAF are written, through `lofty` and, for CAF, an own `info` chunk
writer that Apple reads. ABI version 4 (T-A to T-K in DECISIONS). MP3 and AAC
output stay out until a pure-Rust encoder with a fitting license exists.

Follow-ups left for later: bounded-memory retagging of MP4/M4A, WAV and Ogg
(lofty reads them into memory; own streaming writers belong with stage 4, T-H),
and reopening a 0-frame FLAC (frustbite writes a valid file, tagged or not, but
its decoder rejects it).

### Stage 4: Large files and CLI

Streaming decode as a `Stream` of PCM chunks, a `frustbite info|waveform|convert|trim`
command line tool, and docs for every section. The CLI is installed with a
command (see the `dart compile exe` item below).

### Stage 5: Publishing (done)

The package is on pub.dev with the prebuilt libraries of all 12 targets,
released through the chain in CONTRIBUTING (tag `frustbite-v<version>`, CI
builds and stages the package, manual publish); 0.0.4 to 0.1.0 went out this
way.

## Open items

- **A player package.** frustbite does not play audio; apps hand `toWav()`
  bytes to a player package, and the showcase uses `audioplayers`. A separate
  package on the same Rust core (for example `frustbite_player`) would let
  apps play without a third-party player. The `frustbite` package itself stays
  free of dependencies.
- **Android minimum below API 30.** The NDK pin and the 16 KB alignment set
  API 30 today (R27). Lowering it needs a CI verification that the libraries
  load on an older emulator image.
- **A `dart compile exe` path.** `dart compile exe` cannot use packages with
  build hooks. Stage 4's CLI gets an install command (as ws does with
  `dart run ws:install`) that builds the executable with the hook's output.
- **Per-OS user-define docs polish.** The per-OS `source` map is documented
  with one example; add examples for CI (a Linux runner that builds, desktop
  that uses the bundled library).
- **Pinned dependencies.** `symphonia`, `symphonia-core` and `opus-pure` stay
  pinned on purpose (R13, R14); a bump needs the manual check those rulings
  describe.
- **iOS privacy manifest.** Re-run `nm -u` on the iOS libraries when the Rust
  dependencies change (D-K).
