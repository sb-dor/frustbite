# FLAC and Opus encoding design

Date: 2026-11-29. Size: a project (stage 3, first half: encoders; tag writing stays for later).

## Intent

frustbite writes only WAV today: about 10 MB a minute, which is too big to send or keep.
People want to **make files smaller**, both voice messages and music. Opus gives the real
saving (10 to 40 times smaller than WAV); FLAC halves the size with no loss. Both must work
the same on all 12 native targets and on the web, and an Opus file must also be playable by
an iPhone on its own, without frustbite or a third-party player.

## Goals

- Encode the result of an edit, or any source as it is, to:
  - **FLAC** (lossless, levels 0 to 8, 16- or 24-bit);
  - **Opus in Ogg** (the cross-platform standard: Android, browsers, Telegram, WhatsApp, VLC);
  - **Opus in CAF** (plays on iPhone and Mac through every Apple API).
- Opus presets for the two jobs people named: **voice** (mono, 24 kbps, speech mode) and
  **music** (up to stereo, 96 kbps, music mode), plus an explicit bitrate.
- **Read** Opus in CAF too, so a CAF made on an iPhone opens in frustbite anywhere (for
  example on Android, to convert to WAV for playback).
- One Dart entry point for every output format: `encode` / `saveAs` and their async forms.
  `toWav` / `saveWav` stay unchanged.
- Works on the web (`encode`; `saveAs` throws `UnsupportedError` as `saveWav` does).
- The showcase editor can save as WAV, FLAC, Opus voice, Opus music, Ogg or CAF.

## Non-goals

- Tag writing (`writeTags`), the other half of stage 3. Encoded files carry no tags beyond
  what a container requires (the Opus vendor string).
- MP3 and AAC output (no pure-Rust encoder with a fitting license; see the README).
- Opus in MP4 or WebM output: Apple plays MP4 Opus only through AVPlayer and WebM not at all
  (spike below); Ogg and CAF cover the needs.
- More than two channels in an Opus file (needs channel-mapping family 1), and a proper
  surround-to-stereo downmix. The limit applies to the **output**: a source with more than two
  channels encodes to mono Opus (the voice preset or `channels: 1`, which average all channels),
  but stereo Opus from it fails with `UnsupportedFormat` in the core, because the existing
  many-to-two conversion keeps two channels and drops the rest (centre included). My call. FLAC
  takes up to 8 channels as they are.
- Streaming or chunked encoding: everything stays in memory, like WAV today (stage 4 adds
  streaming).
- A Dart-side dependency of any kind.

## Anti-goals

- Any C code, a build-time C compiler, or a crate that does not build and run on
  `wasm32-unknown-unknown`.
- A dependency outside MIT, Apache-2.0, BSD, Zlib or MPL-2.0 (whole tree).
- Breaking existing calls: `toWav`, `saveWav`, `render` and their async forms keep their
  signatures and behavior.
- An Opus file whose decoded length differs from the source (wrong pre-skip or end trim), or
  a CAF that only some Apple APIs accept.

## Constraints

- Rules in `AGENTS.md`: pure Rust, wasm, licenses; never edit generated files; ABI bump rules;
  error code 7 is reserved for `EncodingError`.
- New dependency versions are pinned exactly (`=x.y.z`): every candidate is a 2026 project.
- `THIRD_PARTY_LICENSES.md` is regenerated from `Cargo.lock`
  (`python3 -I native/tool/third_party_licenses.py`); CI checks it.
- Each native library grows by about 0.4 MB (measured below). That is accepted.

## The spike (2026-11-29, throwaway)

Results and scripts are outside the repository; the numbers that decided this design:

**Encoders** (host aarch64-apple-darwin and wasm32, each run inside its wasm module under Node):

| | Pick | Why | Size added (host / wasm) |
| --- | --- | --- | --- |
| FLAC | `libflac-rs` 0.143.1, BSD-3 | no dependencies, no `unsafe`, lossless with a valid MD5, size within a few percent of ffmpeg's level 5, identical bytes on host and wasm, takes the whole signal at once | +49 / +43 KiB |
| Opus | `opus-pure` 0.2.5, BSD-3 (already the frustbite decoder, pinned) | quality at the level of libopus (SNR 12.78 vs 12.81 dB for speech at 24 kbps; 37.69 vs 36.46 dB for music at about 96 kbps), all five Opus input rates, bitrate / complexity / VBR / application (VOIP, audio) settings | +339 / +315 KiB on top of the decoder |
| Ogg | `opus-pure`'s own Ogg writer | the only built-in writer with correct pre-skip, granule positions and end trim; the decoded length equals the input | included above |

Rejected: `flacenc` (its default features start threads; larger), `rusty_flac` (traps on wasm
in its default build), `ruopus` (5 to 40 times slower; loses everything above 12 kHz; its Ogg
writer cuts the end), `rusty-opus` (its encoder delay changes with the coding mode, so a
header cannot state it), `opus-rs` (larger, no better).

**Apple playback** (iOS 26.5 simulator, macOS 26.7; probe with AVAudioFile, AVAudioPlayer and
AVPlayer, which Flutter players use):

| Output | iOS AVAudioFile | AVAudioPlayer | AVPlayer |
| --- | --- | --- | --- |
| FLAC `.flac` | OK | OK | OK |
| Opus in CAF laid out as below | OK | OK | OK |
| Opus in Ogg | OK | speech OK, stereo music "not ready" | OK |
| Opus in MP4 | length 0 | duration 0 | OK |
| Opus in WebM | fail | fail | fail |

Public sources put Opus in CAF at iOS 11 and later; frustbite's minimum is iOS 16. Only the
iOS 26.5 runtime was available, so older versions were not run.

## Approaches

1. **One entry point with a format value (picked).** `encode(AudioOutput)` and
   `saveAs(path, AudioOutput)`, async forms; `AudioOutput` is a sealed type with one class per
   format, each holding only its own settings. Four methods now and no new ones per future
   format; the compiler rejects a bitrate for FLAC; the Rust side gets one new export that takes
   the output settings as JSON, the same way edits are already passed (decision E-A).
2. **Methods per format** (`toFlac`, `saveFlac`, `toOpus`, `saveOpus`, ... and async forms).
   Simple to read, but about 12 methods now and 4 more per format, and one ABI export per
   format.
3. **Saving by file extension** (`saveToFile('x.opus')` picks the format). Short, but settings
   (bitrate, preset, level) still need a parameter, and `.opus` vs `.ogg` vs `.caf` is easy to
   get wrong. Rejected.

The author picked approach 1 on my recommendation.

## Design

### Dart API

```dart
// Bytes, in memory (all platforms, the web included):
final voice = await clip.edit().trimSilence().normalize().encodeAsync(AudioOutput.opusVoice());
final song = audio.encode(const AudioOutput.flac());                    // a source as it is
// Files (not on the web):
audio.saveAs('song.flac', const AudioOutput.flac(level: 8));
audio.saveAs('voice.caf', AudioOutput.opusVoice(container: OpusContainer.caf));
await audio.edit().trim(end: d).saveAsAsync('clip.ogg', AudioOutput.opusMusic(bitrate: 128000));
```

- `sealed class AudioOutput` with `const` subclasses `WavOutput({WavFormat format = pcm16})`,
  `FlacOutput({int level = 5, FlacBitDepth bitDepth = FlacBitDepth.bits16})` and
  `OpusOutput({OpusApplication application, int? channels, int bitrate,
  OpusContainer container = OpusContainer.ogg, int complexity = 10, bool vbr = true})`;
  factory shortcuts `AudioOutput.wav()`, `AudioOutput.flac()`, `AudioOutput.opusVoice()`
  (voice application, mono, 24 000 bps) and `AudioOutput.opusMusic()` (audio application,
  source channels up to 2, 96 000 bps). Named constructors take overrides (`bitrate`,
  `container`, ...). My call: the class prefix avoids clashes with user names like `Opus`.
- New enums: `FlacBitDepth { bits16, bits24 }`, `OpusContainer { ogg, caf }`,
  `OpusApplication { voice, music }` (wire values to the VOIP / AUDIO Opus applications).
- Methods on both `AudioEdit` and `Frustbite` (a `Frustbite` call is an edit with no
  operations, like `toWav`): `Uint8List encode(AudioOutput)`,
  `Future<Uint8List> encodeAsync(AudioOutput)`, `void saveAs(String path, AudioOutput)`,
  `Future<void> saveAsAsync(String path, AudioOutput)`. `saveAs` never looks at the extension;
  `AudioOutput.fileExtension` (`wav`, `flac`, `ogg`, `caf`) helps callers name files.
- Validation in Dart before the native call, with `ArgumentError`: FLAC level 0..8; Opus
  bitrate 6 000..510 000 bps; complexity 0..10; channels 1 or 2 when given.
- `toWav(format:)` / `saveWav` stay and behave exactly as now (they may call `encode`
  internally).
- Errors from the core: `EncodingError` (code 7, new `EncodingException`) when an encoder
  fails; `UnsupportedFormat` for a format left out of the build or for Opus with more than two
  channels; `InvalidParameter` for out-of-range settings that slipped past Dart.

### Rust core

- New export `frustbite_render_encoded(audio, sources, sources_len, ops, ops_len, output,
  output_len, out, out_len)`: `output` is UTF-8 JSON such as
  `{"format":"opus","application":"voip","channels":1,"bitrate":24000,"container":"caf",
  "complexity":10,"vbr":true}`, `{"format":"flac","level":5,"bits":16}` or
  `{"format":"wav","sample":"pcm16"}`. It renders the PCM as `frustbite_render_wav` does
  (`render_pcm`), then encodes; the result is freed with `frustbite_free_bytes`.
  `frustbite_render_wav` stays.
- **ABI version 3** (`FRUSTBITE_ABI_VERSION` and `frustbiteAbiVersion` together), because of
  the new export and the new container value; `verify_native.sh` expects 17 exports.
- Error code 7 becomes `EncodingError`; `FrustbiteContainer::Caf = 7` is added. Both enums are
  regenerated into the header and `lib/src/enums.dart` (`tool/generate_bindings.dart`), and the
  web runtime gets the new export.
- New modules: `encode.rs` (parse the output JSON, dispatch), `flac_enc.rs` (libflac-rs:
  quantize the float PCM with the same rounding and clamping as `wav.rs`, 16 or 24 bit, the
  level as given), `opus_enc.rs` (opus-pure encoder; Ogg through opus-pure's writer with the
  vendor string `frustbite`; CAF through `caf.rs`), `caf.rs` (write and read Opus in CAF).
- **Opus input**: always encoded at 48 kHz, the rate Opus decoders output and CAF states; a
  source at another rate is resampled with the existing rubato path first (my call: simpler and
  one CAF layout; encoding 16 kHz speech directly would only save some CPU). The voice preset (and
  `channels: 1`) downmixes to mono with the existing `toMono` mixing; music keeps mono or
  stereo. Frames of 20 ms. Pre-skip comes from the encoder's lookahead; the end is trimmed so the
  decoded length equals the source length (after resampling).
- **CAF layout**, reproduced from Apple's `afconvert` output and verified on iOS: header
  `caff` version 1; `desc` (48000.0, `opus`, flags 0, bytesPerPacket 0, framesPerPacket = the
  frame size at 48 kHz, channels, bits 0); `kuki`, 28 bytes, seven big-endian u32:
  `0x800, 48000, framesPerPacket, -1000, channels, 0, 0` (a 24-byte cookie plays in AVPlayer
  only); `chan` with `kAudioChannelLayoutTag_Mono` (100<<16 | 1) or `_Stereo` (101<<16 | 2);
  `pakt` (packet count, valid frames, priming = pre-skip, remainder frames, one BER varint per
  packet size); `data` (u32 edit count 0, then the raw Opus packets).
- opus-pure 0.2.5 has its own `CafOpusWriter`, but its layout differs from the one verified on
  iOS (no `kuki`, `pakt` after `data`, an `info` chunk), so frustbite writes CAF itself as above.
  Reading may reuse opus-pure's `CafOpusReader` or `caf.rs`; that is the builder's choice, as
  long as the afconvert fixture and frustbite's own CAF both open.
- **Reading CAF**: the probe recognizes `caff` with an `opus` `desc` and opens it as container
  `Caf`, codec `Opus`; packets come from `pakt` + `data` and go to the existing opus-pure decoder
  path (pre-skip from `pakt` priming, end trim from the remainder). CAF with other codecs gives
  `UnsupportedFormat`. Tags: none.
- **Cargo features**: no new names. The `flac` feature also pulls `libflac-rs`; the `opus`
  feature also enables the Opus encoder and CAF. A build without a feature returns
  `UnsupportedFormat` for that output. `supportedFormats` in `local_build.dart` is unchanged.
- Dependencies: `libflac-rs = "=0.143.1"` (optional, under `flac`). opus-pure stays `=0.2.5`;
  it has no feature gate for its encoder or Ogg writer (its only feature is `probe`).

### Showcase

The editor's save row gets a format dropdown: WAV (16-bit, 24-bit, float), FLAC, Opus voice,
Opus music, and an Ogg / CAF choice for Opus. Save writes `<name>-edited.<ext>` with the matching
MIME type (`audio/flac`, `audio/ogg`, `audio/x-caf`). Playback stays through WAV.

### Tests

- Rust: FLAC round trip through frustbite's own decoder is sample-exact for 16 and 24 bit at
  several rates and channel counts; Opus (Ogg and CAF) decodes through frustbite to the source
  length exactly, with an SNR floor against the source for the speech and music fixtures
  (thresholds set from the spike numbers with margin); CAF write then read round trip; a CAF made
  by `afconvert` (added as a fixture) opens and decodes; output JSON parsing and every error path
  (bad level, bitrate, >2 channels for Opus, unknown format).
- Dart: `encode` / `saveAs` / async forms for each output on the fixtures; `ArgumentError`s;
  `toWav` unchanged; disposed and busy checks like the other terminals.
- Web (Chrome, dart2js and dart2wasm): `encode` for FLAC and both Opus containers.
- `verify_native.sh` export count; the license file check.
- Apple playback check: a CI step on the macOS runner decodes the CAF and FLAC outputs with
  `afconvert` (AudioToolbox, the same decoders as iOS). The iOS probe from the spike is not part
  of CI.

### Docs

README (package and root): the Output formats section and the "does not do" list say FLAC and
Opus are written now; the docs site gets an encoding section on the editing page; the
developer guide (both languages) gets the new modules and export; CHANGELOG; ROADMAP marks
stage 3's encoders done and keeps tag writing open; a decision entry in `docs/DECISIONS.md`
for the choices here.

## Left to the builder

- Module boundaries inside the Rust crate beyond the four named, and the exact JSON field
  names, as long as Dart and the core agree and the web uses the same bytes.
- The SNR thresholds and fixture choice for the Opus tests.
- How the showcase dropdown looks, within the existing Material 3 theme.
- Whether `toWav` delegates to `encode` internally.
- Release numbering; the author releases.
