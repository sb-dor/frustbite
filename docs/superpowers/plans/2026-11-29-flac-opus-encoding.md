# FLAC and Opus Encoding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** frustbite encodes any source or edit to FLAC, Opus in Ogg and Opus in CAF, and reads Opus in CAF, on all 12 native targets and the web.

**Architecture:** The Rust core gets one new export, `frustbite_render_encoded`, that renders PCM like `frustbite_render_wav` and then encodes it according to an output-settings JSON (the same pattern as the edit ops). FLAC uses `libflac-rs`; Opus uses the already pinned `opus-pure` encoder and Ogg writer; CAF is written by hand and read through symphonia's CAF demuxer. Dart gets a sealed `AudioOutput` type and `encode` / `saveAs` terminals on `AudioEdit` and `Frustbite`.

**Tech Stack:** Rust 1.100.0 (edition 2024), symphonia 0.6.1, opus-pure 0.2.5, libflac-rs 0.143.1, rubato 5.1; Dart 3 (`dart:ffi`, `dart:js_interop`), Flutter for the showcase.

**Spec:** `docs/superpowers/specs/2026-11-29-flac-opus-encoding-design.md`

## Global Constraints

- Pure Rust dependencies only; each must build and run on `wasm32-unknown-unknown`. Licenses MIT, Apache-2.0, BSD, Zlib or MPL-2.0, whole tree (`AGENTS.md`).
- New dependency versions pinned exactly: `libflac-rs = "=0.143.1"`; `opus-pure` stays `=0.2.5`; `symphonia` stays `=0.6.1` (add the `caf` feature).
- Never edit generated files (`native/include/frustbite.h`, `lib/src/bindings/bindings.dart`, `lib/src/enums.dart`): change Rust or `tool/generate_bindings.dart`, then run `dart tool/generate_bindings.dart` from `packages/frustbite/`.
- ABI version 3: `FRUSTBITE_ABI_VERSION` in `native/src/ffi.rs` and `frustbiteAbiVersion` in `packages/frustbite/lib/src/abi.dart` change together.
- Error code 7 becomes `EncodingError`. `FrustbiteContainer::Caf = 7`.
- No new Cargo feature names: `flac` also pulls `libflac-rs`; `opus` also enables the Opus encoder, CAF writing and `symphonia/caf`. `supportedFormats` in `lib/src/hook/local_build.dart` is unchanged.
- Opus is always encoded at 48 kHz, 20 ms frames (960 samples). Presets: voice = VOIP application, 1 channel, 24 000 bps; music = AUDIO application, source channels (1 or 2), 96 000 bps. Defaults: complexity 10, VBR on, container Ogg.
- Opus output above 2 channels fails with `UnsupportedFormat`; mono output from any channel count averages the channels (the existing `set_channels(1)`).
- FLAC: level 0..8 (default 5), 16 or 24 bit (default 16), up to 8 channels; quantize with the same rounding and clamping as `wav.rs`.
- CAF layout exactly as in the spec's Design section (28-byte `kuki`: `0x800, 48000, 960, -1000, channels, 0, 0`).
- Decoded length of every Opus output equals the source frame count after resampling to 48 kHz.
- `toWav`, `saveWav`, `render` and their async forms keep their signatures and behavior.
- `THIRD_PARTY_LICENSES.md` (root and package) regenerated after any `Cargo.lock` change: `python3 -I native/tool/third_party_licenses.py`; CI runs it with `--check`.
- Commands: `source "$HOME/.cargo/env"` first. Rust from `native/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo clippy --target wasm32-unknown-unknown -- -D warnings`. Dart from `packages/frustbite/`: `dart analyze --fatal-infos`, `dart test`; web: `dart tool/build_wasm.dart test/frustbite.wasm && dart test -p chrome test/frustbite_wasm_test.dart` (also with `--compiler dart2wasm`).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. An empty source (0 frames) encodes to a valid file that frustbite reopens with 0 frames, for FLAC, Ogg and CAF; it is not an error. (Task 1, Task 2, Task 3)
2. A source shorter than one Opus frame or than the pre-skip (for example 100 samples) round-trips to exactly that length. (Task 2, Task 3)
3. A 44.1 kHz source encoded to Opus decodes to `round(frames * 48000 / 44100)` frames, the length the existing `resample` produces. (Task 2)
4. Samples outside [-1, 1] clamp in FLAC like in integer WAV, and FLAC works at unusual rates (8 000, 96 000, 192 000 Hz) and for 3 to 8 channels. (Task 1)
5. `encode` on a disposed `Frustbite`, or while another async call runs, behaves like `toWav` (StateError), and `saveAs` on the web throws `UnsupportedError`. (Task 5)

---

### Task 1: Output settings and the FLAC encoder (Rust)

**Files:**
- Create: `native/src/encode.rs`, `native/src/flac_enc.rs`
- Modify: `native/Cargo.toml` (dependency + `flac` feature), `native/src/lib.rs` (modules), `native/src/wav.rs` (share the quantizer), `THIRD_PARTY_LICENSES.md`, `packages/frustbite/THIRD_PARTY_LICENSES.md` (regenerated)

**Interfaces:**
- Produces:
  - `pub enum Output { Wav(FrustbiteWavFormat), Flac { level: u32, bits: u32 }, Opus(OpusSettings) }` in `encode.rs`
  - `pub struct OpusSettings { pub application: OpusApplication, pub channels: Option<u32>, pub bitrate: u32, pub container: OpusContainer, pub complexity: u32, pub vbr: bool }`, `pub enum OpusApplication { Voip, Audio }`, `pub enum OpusContainer { Ogg, Caf }`
  - `pub fn parse_output(json: &[u8]) -> Result<Output, Code>`: JSON `{"format":"wav","sample":"pcm16"|"pcm24"|"float32"}`, `{"format":"flac","level":0..8,"bits":16|24}`, `{"format":"opus","application":"voip"|"audio","channels":null|1|2,"bitrate":6000..510000,"container":"ogg"|"caf","complexity":0..10,"vbr":bool}`; missing fields take the defaults above; unknown format or out-of-range value → `Code::InvalidParameter`.
  - `pub fn encode(pcm: Decoded, output: &Output) -> Result<Vec<u8>, Code>` (dispatch; Opus arm returns `Code::UnsupportedFormat` until Task 2, and the arm of a format whose feature is off returns `Code::UnsupportedFormat`)
  - `pub fn encode_flac(pcm: &Decoded, level: u32, bits: u32) -> Result<Vec<u8>, Code>` in `flac_enc.rs`
  - `pub(crate) fn quantize(sample: f32, bits: u32) -> i32` in `wav.rs`, used by both WAV and FLAC
- Consumes: `crate::decode::Decoded`, `crate::wav::FrustbiteWavFormat`, `crate::error::FrustbiteErrorCode as Code`.

- [ ] **Step 1: Write the failing tests** (in `flac_enc.rs` and `encode.rs` `#[cfg(test)]` modules; decode back through `FrustbiteAudio::open_memory(&bytes, None)` and `.decode()`):
  - `flac_round_trip_is_sample_exact_16_bit`: a 16-bit-quantized sine at 44 100 Hz stereo → `encode_flac(&pcm, 5, 16)` → decoded samples equal `quantize(x,16) as f32 / 32768.0` for every sample.
  - `flac_round_trip_is_sample_exact_24_bit`: same at 48 000 Hz mono, bits 24, divisor 8 388 608.
  - `flac_rates_and_channels`: rates 8 000, 96 000, 192 000 with 1 channel and 48 000 with 3 and 8 channels all round-trip with `info().sample_rate` and `channels` unchanged.
  - `flac_clamps_out_of_range`: samples 1.5 and -1.5 decode to the 16-bit extremes, as `wav::encode` with `Pcm16` does.
  - `flac_empty_source`: 0 frames → bytes that reopen with 0 frames.
  - `flac_levels_are_lossless`: levels 0 and 8 decode to the same samples as level 5.
  - `parse_output_defaults_and_errors`: `{"format":"flac"}` → `Flac{level:5,bits:16}`; `{"format":"opus"}` → audio app, `channels: None`, 96 000, Ogg, 10, vbr; `level: 9`, `bits: 20`, `bitrate: 5000`, `complexity: 11`, `channels: 3`, `{"format":"mp3"}` and invalid JSON each → `InvalidParameter`.
  - `encode_wav_matches_wav_encode`: `encode(pcm, &Output::Wav(Pcm24))` equals `wav::encode(&pcm, Pcm24)`.

- [ ] **Step 2: Run them to see them fail**: `cargo test flac_ parse_output encode_wav` → FAIL (modules missing).

- [ ] **Step 3: Implement.** Add `libflac-rs = { version = "=0.143.1", optional = true }` and `flac = ["symphonia/flac", "dep:libflac-rs"]`. `encode_flac`: interleaved `Vec<i32>` from `quantize`, `libflac_rs::Encoder::new(libflac_rs::EncoderConfig::new(channels, bits, rate).with_compression_level(level)).encode(&samples)`; map any encoder failure to `Code::EncodingError` (the variant arrives in Task 4: until then add `EncodingError = 7` to `FrustbiteErrorCode` in `error.rs` here, replacing the "reserved" comment); channels 0 or more than 8, or rate 0 → `InvalidParameter`. Refactor `wav.rs` integer paths to call `quantize`.

- [ ] **Step 4: Run** `cargo test` (all green), `cargo clippy --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -- -D warnings`, `cargo test --no-default-features --features wav` (FLAC arm returns `UnsupportedFormat`; add `flac_disabled_is_unsupported` under `#[cfg(not(feature = "flac"))]`).

- [ ] **Step 5: Regenerate licenses** `python3 -I native/tool/third_party_licenses.py` from the repo root, then `--check` passes.

- [ ] **Step 6: Commit** `feat(native): output settings and FLAC encoding`.

### Task 2: Opus encoding in Ogg (Rust)

**Files:**
- Create: `native/src/opus_enc.rs`
- Modify: `native/src/encode.rs` (Opus arm), `native/src/edit.rs` (make `set_channels` and `resample` `pub(crate)`), `native/src/lib.rs`

**Interfaces:**
- Consumes: `OpusSettings`, `OpusApplication`, `OpusContainer` (Task 1); `Decoded::set_channels(&mut self, usize)`, `Decoded::resample(&mut self, u32) -> Result<(), Code>`.
- Produces:
  - `pub struct OpusPackets { pub channels: u32, pub pre_skip: u16, pub valid_frames: u64, pub packets: Vec<Vec<u8>> }` (all 960-sample packets at 48 kHz)
  - `pub fn encode_opus_packets(pcm: Decoded, settings: &OpusSettings) -> Result<OpusPackets, Code>`
  - `pub fn write_ogg(packets: &OpusPackets) -> Result<Vec<u8>, Code>` (vendor string `frustbite`)
  - `pub fn encode_opus(pcm: Decoded, settings: &OpusSettings) -> Result<Vec<u8>, Code>` (dispatches on container; the CAF arm calls `crate::caf::write_caf` from Task 3 and returns `UnsupportedFormat` until then)

- [ ] **Step 1: Write the failing tests** (`opus_enc.rs`; decode back through frustbite as in Task 1; build inputs from `test/fixtures/tone.wav` and a generated sine):
  - `ogg_voice_decodes_to_source_length`: 48 kHz mono sine, voice settings → reopened `info().total_frames` and decoded frames equal the input frames; `channels == 1`.
  - `ogg_music_keeps_stereo_and_length`: 48 kHz stereo → 2 channels, same length.
  - `ogg_resamples_44100`: 44 100 Hz stereo, N = 44 100 frames → decoded frames == `round(N * 48000 / 44100)` (= 48 000).
  - `ogg_snr_floor`: speech-like and music-like fixtures (a sine sweep and `tone.wav`) at 24 kbps mono and 96 kbps stereo → SNR against the 48 kHz input ≥ a floor the implementer sets from measured values minus 3 dB, recorded in the test with the measured value in a comment.
  - `ogg_short_and_empty`: 100 frames → exactly 100 frames back; 0 frames → a file that reopens with 0 frames.
  - `opus_more_than_two_channels`: 6-channel input with music settings → `Err(UnsupportedFormat)`; with `channels: Some(1)` → mono output of the same length.
  - `ogg_bitrate_is_respected`: a 10 s 48 kHz stereo sine at 64 000 bps CBR (`vbr: false`) → file size within ±15 % of `64000 / 8 * 10` bytes.

- [ ] **Step 2: Run** `cargo test ogg_ opus_` → FAIL.

- [ ] **Step 3: Implement.** Order: target channels = `settings.channels` or (voice → 1, music → source channels); target > 2 → `UnsupportedFormat`; `set_channels(target)`; `resample(48000)`; `opus_pure::OpusEncoder::new(48000, ch, Application::{Voip|Audio})`, set `bitrate_bps`, `complexity`, `rate_control` (`RateControl::Cbr` when `!vbr`); `pre_skip = encoder.lookahead()`; feed `ceil((frames + pre_skip) / 960)` frames zero-padded at the end; `valid_frames = frames`. `write_ogg`: `opus_pure::OpusHead::for_encoder` (or an equivalent head with `pre_skip`, channels, input rate 48 000), `opus_pure::OggOpusWriter`, last packet through `write_packet_with_duration` so the final granule is `pre_skip + valid_frames`. Encoder errors → `EncodingError`.

- [ ] **Step 4: Run** the Rust command set from Global Constraints, and `cargo test --no-default-features --features wav` (Opus arm → `UnsupportedFormat`, test `opus_disabled_is_unsupported`).

- [ ] **Step 5: Commit** `feat(native): Opus encoding in Ogg`.

### Task 3: Opus in CAF, writing and reading (Rust)

**Files:**
- Create: `native/src/caf.rs`, `packages/frustbite/test/fixtures/tone_apple.caf` (Apple-made)
- Modify: `native/Cargo.toml` (`opus = ["dep:opus-pure", "symphonia/ogg", "symphonia/mkv", "symphonia/caf"]`), `native/src/opus_enc.rs` (CAF arm), `native/src/opus.rs` (accept the Apple cookie), `native/src/probe.rs` (container `Caf`), `packages/frustbite/tool/generate_fixtures.sh`, `packages/frustbite/test/fixtures/README.md`

**Interfaces:**
- Consumes: `OpusPackets` (Task 2).
- Produces:
  - `pub fn write_caf(packets: &OpusPackets) -> Vec<u8>` in `caf.rs`
  - `FrustbiteContainer::Caf = 7` (doc comment "Apple Core Audio Format"), `from_hint(7)`, `extension() == "caf"`, `from_format(FORMAT_ID_CAF)`
  - Opus streams opened from CAF: channels from the cookie's fifth field (or the codec params), pre-skip from the track's delay (CAF priming), output gain 0.

- [ ] **Step 1: Make the fixture.** In `generate_fixtures.sh` add a macOS-only line (skipped with a message elsewhere): `afconvert -f caff -d opus@48000 -b 32000 -c 1 tone.wav tone_apple.caf` from the existing 1-s tone; run it, commit the file, and add it to the fixtures README with its source and license (CC0, generated).

- [ ] **Step 2: Write the failing tests** (`caf.rs` and `probe.rs` tests):
  - `caf_layout_matches_apple`: parse the bytes of `write_caf` for a mono and a stereo input: header `caff` 1 0; chunk order `desc`, `kuki`, `chan`, `pakt`, `data`; `desc` = 48000.0, `opus`, 0, 0, 960, channels, 0; `kuki` is 28 bytes `0x800, 48000, 960, -1000, channels, 0, 0`; `chan` tag `100<<16|1` or `101<<16|2`; `pakt` packet count, `valid_frames`, priming = `pre_skip`, remainder = `packets*960 - pre_skip - valid_frames`, then one BER varint per packet; `data` starts with a u32 0 and its remaining length equals the sum of packet sizes.
  - `caf_round_trip_exact_length`: voice and music settings with `container: Caf` → reopen: container `Caf`, codec `Opus`, sample rate 48 000, channels, and decoded frames equal the input frames (also for 100 frames and 0 frames).
  - `caf_reads_apple_fixture`: `tone_apple.caf` opens as `Caf`/`Opus`, mono, and decodes to the tone's length (±0 frames against `afinfo`'s valid frames, written in the test).
  - `caf_non_opus_is_unsupported`: a CAF with `desc` format `lpcm` (build a tiny one in the test) → `UnsupportedFormat` on open.

- [ ] **Step 3: Run** `cargo test caf_` → FAIL.

- [ ] **Step 4: Implement.** `write_caf` per the layout (BER varint: 7-bit groups, high bit on all but the last byte). In `opus.rs`, when `extra_data` does not start with `OpusHead` but is a 28-byte cookie whose first u32 BE is `0x800`, build the stream from it (channels field; no gain); in `probe.rs` take `pre_skip` from `track.delay` for that case, keep OpusHead behavior unchanged for Ogg/WebM. Make sure the decode path trims the CAF remainder (symphonia sets `track.padding`; check that packets carry `trim_end` or apply the padding) so the test's exact length holds. CAF with a codec other than Opus → `UnsupportedFormat` (the codec registry has no decoder for it; map the error).

- [ ] **Step 5: Run** the Rust command set; also `cargo test --no-default-features --features wav,mp3` builds without CAF.

- [ ] **Step 6: Regenerate licenses** (symphonia-format-caf is MPL-2.0), `--check`.

- [ ] **Step 7: Commit** `feat(native): Opus in CAF, writing and reading`.

### Task 4: The FFI export and ABI 3

**Files:**
- Modify: `native/src/ffi.rs`, `native/src/error.rs`, `native/src/probe.rs` (enum docs only if needed), `packages/frustbite/lib/src/abi.dart`, `tool/verify_native.sh` (`EXPECTED_EXPORTS=17`), generated `native/include/frustbite.h`, `packages/frustbite/lib/src/bindings/bindings.dart`, `packages/frustbite/lib/src/enums.dart` (via the generator)

**Interfaces:**
- Consumes: `encode::parse_output`, `encode::encode` (Tasks 1–3).
- Produces: `pub unsafe extern "C" fn frustbite_render_encoded(audio: *const FrustbiteAudio, sources: *const *const FrustbiteAudio, sources_len: usize, ops: *const u8, ops_len: usize, output: *const u8, output_len: usize, out: *mut *mut u8, out_len: *mut usize) -> FrustbiteErrorCode`; result freed with `frustbite_free_bytes`. `FRUSTBITE_ABI_VERSION = 3`. Generated Dart enums gain `FrustbiteErrorCode.encodingError` (7) and `FrustbiteContainer.caf` (7).

- [ ] **Step 1: Write the failing tests** (`ffi.rs` tests, same style as the `frustbite_render_wav` tests):
  - `render_encoded_flac_and_opus`: a WAV handle, no ops, outputs `{"format":"flac"}`, `{"format":"opus","container":"ogg"}`, `{"format":"opus","container":"caf"}` → Success, non-empty bytes that reopen with the expected container.
  - `render_encoded_applies_ops`: ops `[{"op":"trim",...}]` shorten the encoded result like `frustbite_render_wav` does.
  - `render_encoded_errors`: null `out` → `InvalidPointer`; `output` null with `output_len > 0` → `InvalidPointer`; bad JSON → `InvalidParameter`; `{"format":"wav","sample":"pcm16"}` equals `frustbite_render_wav` with format 0.
  - `abi_version_is_3`.

- [ ] **Step 2: Run** `cargo test render_encoded abi_version` → FAIL.

- [ ] **Step 3: Implement** the export next to `frustbite_render_wav`, reusing `render_pcm`, `boxed_bytes`, `leak_bytes`, `guarded`; doc comment in the style of the neighbours (it goes into the header and bindings). Bump `FRUSTBITE_ABI_VERSION` and `frustbiteAbiVersion` to 3. Run `dart tool/generate_bindings.dart` from `packages/frustbite/`. Set `EXPECTED_EXPORTS=17` in `tool/verify_native.sh`.

- [ ] **Step 4: Run** the Rust command set; `dart analyze --fatal-infos` in `packages/frustbite/` (bindings compile); build the host library and run `tool/verify_native.sh <lib> macos_arm64` (or the host target) → passes with 17 exports.

- [ ] **Step 5: Commit** `feat(native): frustbite_render_encoded, ABI 3`.

### Task 5: Dart API

**Files:**
- Create: `packages/frustbite/lib/src/audio_output.dart`, `packages/frustbite/test/frustbite_encode_test.dart`
- Modify: `packages/frustbite/lib/frustbite.dart` (exports), `lib/src/audio_edit.dart`, `lib/src/frustbite_base.dart`, `lib/src/backend_native.dart`, `lib/src/web/backend_web.dart`, `lib/src/web/wasm_runtime.dart`, `lib/src/frustbite_exception.dart`, `lib/src/audio_enums.dart`, `test/frustbite_wasm_test.dart`

**Interfaces:**
- Consumes: `frustbite_render_encoded` (Task 4) and its generated binding.
- Produces (public API):
  - `sealed class AudioOutput` with `const factory AudioOutput.wav({WavFormat format})`, `const factory AudioOutput.flac({int level = 5, FlacBitDepth bitDepth = FlacBitDepth.bits16})`, `factory AudioOutput.opusVoice({int bitrate = 24000, OpusContainer container = OpusContainer.ogg, int complexity = 10, bool vbr = true})`, `factory AudioOutput.opusMusic({int bitrate = 96000, int? channels, OpusContainer container = OpusContainer.ogg, int complexity = 10, bool vbr = true})`; `String get fileExtension` (`wav`, `flac`, `ogg`, `caf`) and `String get mimeType` (`audio/wav`, `audio/flac`, `audio/ogg`, `audio/x-caf`)
  - `final class WavOutput`, `final class FlacOutput`, `final class OpusOutput` (fields as in the spec: `OpusOutput.application`, `channels`, `bitrate`, `container`, `complexity`, `vbr`)
  - `enum FlacBitDepth { bits16, bits24 }`, `enum OpusContainer { ogg, caf }`, `enum OpusApplication { voice, music }`
  - On `AudioEdit` and `Frustbite`: `Uint8List encode(AudioOutput output)`, `Future<Uint8List> encodeAsync(AudioOutput output)`, `void saveAs(String path, AudioOutput output)`, `Future<void> saveAsAsync(String path, AudioOutput output)`
  - `final class EncodingException extends FrustbiteException` for code 7; `AudioContainer.caf`
  - Backend: `Uint8List renderEncoded(List<BackendAudio> sources, Uint8List ops, Uint8List output)` and `renderEncodedAsync` on both backends.

- [ ] **Step 1: Write the failing tests** (`frustbite_encode_test.dart`, using the existing `open(...)`/`owned(...)` helpers style of `frustbite_edit_test.dart`):
  - `flac round trip`: `tone.wav` → `encode(AudioOutput.flac())` → reopen: `info.container == AudioContainer.flac`, decoded PCM equals `tone.wav`'s.
  - `opus voice and music`: `encode(AudioOutput.opusVoice())` → `opus` codec, 1 channel, `info.totalFrames` equals the 48 kHz-resampled length of the source; `opusMusic()` keeps 2 channels for a stereo source.
  - `caf container`: `opusVoice(container: OpusContainer.caf)` → `AudioContainer.caf`.
  - `edit then encode`: `edit().trim(end: 500 ms).encode(flac)` is half the frames.
  - `saveAs writes the file`: `saveAs(tmpPath, AudioOutput.flac())` → file bytes equal `encode` bytes; `saveAsAsync` the same.
  - `async equals sync`: `encodeAsync` == `encode` for FLAC (deterministic).
  - `argument checks`: `AudioOutput.flac(level: 9)`, `opusVoice(bitrate: 5000)`, `opusMusic(channels: 3)`, `complexity: 11` → `ArgumentError` when `encode` is called (or at construction for non-const factories; pick one and test it).
  - `wav output equals toWav`: `encode(AudioOutput.wav(format: WavFormat.pcm24))` == `toWav(format: WavFormat.pcm24)`.
  - `disposed and busy`: after `dispose()`, `encode` throws `StateError`; `dispose()` during `encodeAsync` throws `StateError` like the other async terminals.
  - `empty source`: a 0-frame WAV encodes to FLAC and Opus that reopen with 0 frames.
  - In `frustbite_wasm_test.dart`: `encode` FLAC, Ogg and CAF round trips; `saveAs` throws `UnsupportedError`.

- [ ] **Step 2: Run** `dart test test/frustbite_encode_test.dart` → FAIL.

- [ ] **Step 3: Implement.** `AudioOutput` builds the output JSON (`toJson()` package-private) with the Global Constraints' field names; `encode` goes through `_busy` like `toWav`; `saveAs` uses `BackendAudio.writeFile`; web `saveAs` throws `UnsupportedError` as `saveWav` does. Map code 7 to `EncodingException` in `checkError`. Add `caf` to `AudioContainer` and its wire mapping. Export the new public names from `lib/frustbite.dart`. Doc comments on every public member, with a short example on `AudioOutput`.

- [ ] **Step 4: Run** `dart analyze --fatal-infos`, `dart test`, the wasm browser tests (dart2js and dart2wasm).

- [ ] **Step 5: Commit** `feat: encode and saveAs with AudioOutput (FLAC, Opus in Ogg and CAF)`.

### Task 6: Apple decode check in CI

**Files:**
- Create: `packages/frustbite/test/apple_decode_test.dart`
- Modify: none in CI if the existing macOS Dart job runs `dart test` (check `.github/workflows/ci.yaml`; if it does not, add the file to that job's command).

**Interfaces:**
- Consumes: `encode` / `saveAs` (Task 5).

- [ ] **Step 1: Write the test** `@TestOn('mac-os')`: encode `tone.wav` to `opusVoice(container: caf)`, `opusMusic(container: caf)`, `opusVoice()` (Ogg) and `flac()` into a temp dir, then run `afconvert -f WAVE -d LEI16 <file> <out.wav>` and `afinfo <file>` with `Process.run`; expect exit code 0 and an `afinfo` "estimated duration" within 0.01 s of the source duration.
- [ ] **Step 2: Run** `dart test test/apple_decode_test.dart` on this Mac → PASS.
- [ ] **Step 3: Commit** `test: Apple decodes frustbite's FLAC and Opus (macOS)`.

### Task 7: Showcase: save in any format

**Files:**
- Modify: `packages/showcase/lib/editor_page.dart`, `packages/showcase/lib/playback.dart` (`SaveFile` gains a MIME type), `packages/showcase/lib/main.dart` if the factory signature changes, `packages/showcase/test/editor_test.dart`

**Interfaces:**
- Consumes: `AudioOutput`, `encodeAsync`, `fileExtension`, `mimeType` (Task 5).
- Produces: `typedef SaveFile = Future<bool> Function(String fileName, Uint8List bytes, String mimeType);`

- [ ] **Step 1: Update the failing test** in `editor_test.dart`: the save test selects "Opus voice" in the format dropdown (key `'output-format'`) and expects `demo-edited.ogg`, `audio/ogg` and bytes starting with `OggS`; add one for "FLAC" (`demo-edited.flac`, `fLaC`) and one for "Opus voice (CAF)" (`.caf`, `caff`).
- [ ] **Step 2: Run** `flutter test` in `packages/showcase/` → FAIL.
- [ ] **Step 3: Implement** a `DropdownButton<AudioOutput>` keyed `'output-format'` replacing the WAV-format dropdown, items: WAV 16-bit, WAV 24-bit, WAV float, FLAC, Opus voice, Opus music, Opus voice (CAF), Opus music (CAF); Save calls `encodeAsync` and `saveFile('$base-edited.${output.fileExtension}', bytes, output.mimeType)`. Keep the existing ~100-column style and braces on every `if`; do not run `dart format` on `main.dart`.
- [ ] **Step 4: Run** `flutter analyze` and `flutter test` → PASS. Run the app on the iOS simulator, save an Opus CAF and an Ogg, and play the CAF in the Files app or with the editor's playback.
- [ ] **Step 5: Commit** `feat(showcase): save as FLAC or Opus`.

### Task 8: Docs, changelog, roadmap, decisions

**Files:**
- Modify: `packages/frustbite/README.md`, `README.md`, `docs/content/03-editing.mdx`, `docs/content/index.mdx`, `docs/DEVELOPER_GUIDE.md`, `docs/DEVELOPER_GUIDE.ru.md`, `packages/frustbite/CHANGELOG.md` (`## Unreleased`), `docs/ROADMAP.md`, `docs/DECISIONS.md`, `AGENTS.md`, `packages/showcase/README.md`

- [ ] **Step 1:** README (package): an "Encoding" section after "Editing" with the `encode` / `saveAs` examples from the spec, the preset table (voice / music, bitrates) and the Ogg vs CAF advice (CAF for iPhone without extra apps, Ogg everywhere else); update "Output formats" (FLAC and Opus are written now; MP3 and AAC still not, with the existing reasons), "What frustbite does not do", Formats (Opus in CAF is read), Roadmap (stage 3: encoders done, tag writing open). Root README: the feature bullet and the short formats paragraph. Docs site: an encoding section on the editing page; index note. Developer guide (both languages): the new modules (`encode.rs`, `flac_enc.rs`, `opus_enc.rs`, `caf.rs`), the export table and count (17), ABI 3, error 7. CHANGELOG `## Unreleased` listing the API, ABI 3, `EncodingException`, `AudioContainer.caf`, the new dependency. ROADMAP stage 3. DECISIONS: a new series "W-A.." for encoding (libflac-rs, opus-pure encoder, CAF layout, 48 kHz, presets, >2-channel rule, no new features). AGENTS.md repo map: the new modules and the error-code line ("Error code 7 is `EncodingError`").
- [ ] **Step 2: Run** `cd docs && npm run docs:build && npm run docs:check` → 0 errors; the developer guides' TOC anchors still match their headings.
- [ ] **Step 3: Commit** `docs: FLAC and Opus encoding`.
