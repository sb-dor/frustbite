## 0.2.2

Saving on the web. The native libraries and the ABI (version 4) are
unchanged.

- New `downloadWav` and `downloadAs` (and `downloadWavAsync`,
  `downloadAsAsync`) on `Frustbite` and `AudioEdit`: the web counterparts of
  `saveWav` and `saveAs`. They take a file name instead of a path and hand the
  result to the browser as a download, with the media type of the format.
  Web only: on other platforms they throw `UnsupportedError`. No new
  dependency.
- On the web, the `UnsupportedError` of `saveWav` and `saveAs` now points at
  `downloadWav` and `downloadAs`. The WebAssembly guide has a new
  "Save a file" section.

## 0.2.1

Web setup. The native libraries and the ABI (version 4) are unchanged.

- Web setup in one command: the package now carries `frustbite.wasm`
  (`prebuilt/web/`), and `dart run frustbite:setup_web` copies it into your
  app's `web/` directory after checking its SHA-256. Run it again after every
  frustbite upgrade. No more manual download from the GitHub Release (still
  possible); see the WebAssembly guide.
- `Frustbite.initialize()` on the web: every error of a module loaded from a
  URL now says to run `dart run frustbite:setup_web` and links the guide; a
  failed request (network, CORS) is now a `StateError` too.
- Fix: the default `frustbite.wasm` is loaded relative to the document's base
  URL (`<base href>`), not the page URL, so a deep link of a Flutter app with
  path URLs (`/songs/1`) no longer looks for `/songs/frustbite.wasm`.

## 0.2.0

Tag writing. The native libraries change: the ABI version is now 4, so an
older native library is refused.

- New `tags` and `cover` arguments on `encode`, `encodeAsync`, `saveAs` and
  `saveAsAsync` (on `Frustbite` and `AudioEdit`). The file gets exactly what
  is passed; nothing is copied from the source on its own
  (`tags: audio.tags, cover: audio.cover` keeps them).
- New `Frustbite.writeTags(bytes, tags, {cover, removeCover, format})` and
  `writeTagsAsync`: the bytes of a whole audio file with new tags, on every
  platform, the web included.
- New `Frustbite.writeTagsToFile(path, tags, {to, inPlace, cover,
  removeCover, format})` and `writeTagsToFileAsync`: into a new file (`to:`)
  or into the file itself (`inPlace: true`), exactly one of the two. The
  result is written to a temporary file next to the destination and renamed
  over it, so an error leaves the destination as it was. Symlinks are
  followed; a read-only destination throws `FrustbiteIoException` and is left
  alone. On the web it throws `UnsupportedError`.
- The 11 fields are written exactly as given, so a null field is removed. A
  field equal to what `tags` reads from the file is left as it is (a second
  genre, a full date stay), and so are the items outside the 11 fields
  (lyrics, custom keys, comments with a description such as `iTunSMPB`) and
  the audio. `cover` replaces the front cover and keeps other pictures,
  `removeCover: true` removes every picture, and neither keeps them.
- Formats: MP3 and AAC (ID3v2.4), MP4/M4A (`ilst`, `covr`), FLAC (Vorbis
  comments, `PICTURE`), Ogg Opus and Vorbis (Vorbis comments,
  `METADATA_BLOCK_PICTURE`), WAV (ID3v2 and RIFF `INFO`, both always
  written; a missing one is created) and Opus in CAF (the `info` chunk, which
  Apple reads; no cover). Every tag already in a file gets the new values,
  except an ID3v2 tag in a FLAC file, which lofty leaves as it is.
  Matroska/WebM throws `UnsupportedFormatException`.
- Invalid tags throw `ArgumentError` before any native call: a string with
  U+0000 (blank strings count as null), `year` outside 1 to 9999, a track or
  disc number or total outside 1 to 65535, an empty cover or one whose MIME
  type is neither `image/...` nor `application/octet-stream`, or both `cover`
  and `removeCover`. Tags and a cover read from a file always pass.
- New `AudioTags.copyWith`, `==` and `hashCode`.
- Tags of Opus in CAF are now read (the `info` chunk). Track and disc numbers
  of 0 now read as null, as a year of 0 already did; so do a year above 9999
  and a track or disc number or total above 65535. `comment` is now the first
  comment without a description (an ID3v2 `iTunSMPB` comment is no longer
  reported). Covers in WebP and TIFF now report `image/webp` and
  `image/tiff`.
- Native: new exports `frustbite_write_tags` (also in wasm) and
  `frustbite_write_tags_file` (native only): 19 exports, ABI version 4. No new
  Cargo features, dependencies or error codes.
- Known limits: `writeTagsToFile` rewrites MP3, AAC and FLAC in the file, but
  reads MP4/M4A, WAV, Ogg and CAF into memory whole. An open `Frustbite`
  keeps returning the tags it read; open a new one after a write. An MP3
  with other data before its first frame and no ID3 tag needs
  `format: AudioContainer.mp3`.
- The showcase saves with the source's tags and cover.

## 0.1.0

FLAC and Opus encoding. The native libraries change: the ABI version is now 3,
so an older native library is refused. Each library grows by about 0.4 MB.

- New `encode`, `encodeAsync`, `saveAs` and `saveAsAsync` on `Frustbite` and
  `AudioEdit`. `toWav` and `saveWav` are unchanged. `saveAs` throws
  `UnsupportedError` on the web; `encode` works there.
- New `AudioOutput`: `AudioOutput.wav()`, `AudioOutput.flac({level, bitDepth})`,
  `AudioOutput.opusVoice({bitrate, container, complexity, vbr})` and
  `AudioOutput.opusMusic({bitrate, channels, container, complexity, vbr})`,
  with `fileExtension` and `mimeType`. New enums `FlacBitDepth` and
  `OpusContainer` (`ogg`, `caf`), `OpusApplication` and the output classes
  `WavOutput`, `FlacOutput` and `OpusOutput`. Settings out of range throw `ArgumentError`
  when `encode` or `saveAs` is called.
- FLAC: levels 0 to 8 (default 5), 16 or 24 bit, up to 8 channels. Opus: voice
  is mono at 24 kbps in speech mode; music keeps the source's channels (up to
  2) at 96 kbps in music mode; Ogg by default, or CAF for iPhone. Opus is
  always encoded at 48 kHz, so other rates are resampled first. Stereo Opus
  from a source with more than two channels throws
  `UnsupportedFormatException`; mono averages all channels.
- New `EncodingException` (error code 7) for an encoder that fails.
- New `AudioContainer.caf`. frustbite now reads Opus in CAF too, including
  files made by Apple's `afconvert`.
- Native: new export `frustbite_render_encoded` (17 exports, ABI version 3),
  container value 7 is `Caf`. New dependency `libflac-rs` 0.143.1 (BSD-3, in
  the `flac` feature) and symphonia's `caf` demuxer (MPL-2.0, in the `opus`
  feature). The `opus-pure` decoder now also encodes. No new Cargo feature
  names.
- Known limits: frustbite cannot open an empty FLAC again (the file is valid;
  the decoder rejects it). An empty source saved as CAF decodes to 648 frames
  of silence on Apple. Encoding works in memory. No tags are written. There is
  still no MP3 or AAC output.
- The showcase saves as WAV, FLAC, or Opus (voice or music, Ogg or CAF).
- Fix: `resample` (and the rate conversion of `append` and `mix` sources)
  could give one frame too many, for example 48 001 frames for 1 s at
  44.1 kHz resampled to 48 kHz. The result is now exactly
  `round(frames * newRate / oldRate)` frames.
- CAF files recorded by `AVAudioRecorder` on iOS (no `chan` chunk, no
  priming) open and decode. An Opus CAF whose packet table comes before its
  audio (the layout Apple, iOS and frustbite write) now also opens when it is
  cut short (a partial download, an interrupted recording) or has an unknown
  `data` size (-1): it decodes the complete packets its table lists, and a
  header that claims more frames than those packets hold reports what they
  hold. An Opus CAF whose description no Opus stream can have is a
  `DecodingException`.
- `decode` reserves memory up front only for as much audio as the source's
  size could hold, so a small file whose header claims a huge length cannot
  make it commit a large buffer (it matters most on the web).
- `decode` (and every edit, which decodes first) now fails with
  `InvalidParameterException` instead of exhausting memory when the decoded
  audio cannot be held: past what a 16-bit WAV can carry natively, past 2^28
  samples (about 93 minutes of 48 kHz stereo) on the web, or when the memory
  cannot be allocated. Opus can pack many short packets into few bytes, so a
  small file can decode to a long one; the waveform and silence detection
  stream and are not limited.

## 0.0.5

Documentation. The library and its native libraries are unchanged from 0.0.4.

- New README section "Why frustbite": the problem it solves, what it offers
  instead of FFmpeg or one plugin per task, and a table of real uses (voice
  messages, podcast and music apps, 16 kHz mono WAV for speech recognition,
  trimming before upload, editors, Opus and Vorbis on iOS, Dart backends).
- New README section "Output formats: WAV, FLAC, Opus, MP3 and AAC": what each
  format is, sizes and compatibility, converting MP3 to WAV, why WAV came
  first, and why there is no MP3 or AAC output yet.
- The README's "Acknowledgements" section is gone. The MIT license texts of
  the projects that parts of the build hook and build scripts are adapted
  from are now in `THIRD_PARTY_LICENSES.md` ("Adapted code").

## 0.0.4

Documentation and pub.dev listing. The library and its native libraries are
unchanged from 0.0.3.

- The README has a new section, "What frustbite does not do". frustbite does
  not play or record audio, encode compressed formats yet, or open URLs. For
  playback, hand `toWav()` bytes to a player package such as `audioplayers`,
  `just_audio` or `media_kit`; there is a short example. Converting first also
  plays Opus and Vorbis on iOS.
- pub.dev metadata: a new description, homepage (the docs site), issue
  tracker, topics and a showcase screenshot.
- The showcase app (not published) has an editor: trim with handles, fades,
  mono, resample, normalize and trim silence, playback before and after, and
  Save as WAV.

## 0.0.3

Editing (stage 2). The first release on pub.dev.

- `audio.edit()` returns an `AudioEdit`: a lazy, immutable chain of `trim`,
  `gain`, `normalize` (peak, default -1 dBFS), `fadeIn`, `fadeOut`,
  `resample` (FFT resampler, 1 to 768000 Hz), `toMono`, `toStereo`,
  `trimSilence`, `append` (optional equal-power crossfade) and `mix` (gain and
  offset). `Frustbite.concat([...], crossfade: ...)` joins sources. Sources of
  another sample rate or channel count are converted automatically.
- Terminals run the chain in one native call: `render()` (a new `Frustbite`
  held as 32-bit float WAV in memory), `toWav()` and `saveWav(path)`, each with
  an async form on a background isolate.
- WAV output (`WavFormat.pcm16`, `pcm24`, `float32`): `audio.toWav()` and
  `audio.saveWav(path)` also convert any supported format to WAV. `saveWav` is
  unavailable on the web.
- `audio.detectSilence(thresholdDb:, minDuration:)` returns `SilenceRange`s,
  decoding without keeping the PCM; `detectSilenceAsync`.
- ABI version 2 (new exports `frustbite_render`, `frustbite_render_wav`,
  `frustbite_detect_silence`, `frustbite_free_u64`): a library built for 0.0.2
  is refused with a clear `StateError`.
- New Rust dependency: `rubato` 5.1 (MIT OR Apache-2.0) and its pure-Rust
  dependencies. The native libraries grow by about 0.5 MB each.

## 0.0.2

Distribution: the native libraries now ship inside the package.

**Breaking for git-dependency users of 0.0.1.** A git dependency has no
`prebuilt/` directory (the libraries are staged into the published package
only), and the old download of release assets is gone. A git dependency now
needs Rust (the hook builds `../../native/` with cargo); otherwise depend on the
package published on pub.dev. The crate no longer carries a local
`aarch64-linux-gnu-gcc` linker setting in `native/.cargo/config.toml`, so a git
dependency on an arm64 Linux host uses the host's own linker.

- The 12 prebuilt libraries are bundled under `prebuilt/` in the pub archive,
  with a `checksums.json` the build hook verifies (SHA-256). Nothing is
  downloaded at build time; the hook works offline and in locked-down CI.
- One file name per target (`libfrustbite.so`, `libfrustbite.dylib`,
  `frustbite.dll`); the target is only the directory name. A macOS or iOS
  build no longer warns about different framework names per architecture.
- User defines: `source: auto | prebuilt | build | none` (a map per OS is
  accepted), `library: <path>` for your own build, and `formats` / `local_build`
  (both mean `source: build`). A typo is an error, never a silent default.
- Source builds work from pub.dev too: the package carries the Rust crate in
  `rust/` and the hook falls back to `cargo build --locked` when no bundled
  library fits, or when `source: build` is set. Cargo is found in
  `~/.cargo/bin` even when it is not on `PATH`.
- `library: <path>` is unchecked (no checksum, no build-time ABI check; the
  runtime ABI check still runs at the first call), a relative path resolves
  against the pubspec that sets it, and combining it with `formats` is an
  error.
- Linux libraries are built with `cargo zigbuild` against glibc 2.17 (was: the
  CI runner's glibc 2.35), so they load on older distributions.
- `build.rs` sets the link flags: 16 KB page alignment on Android, a
  relocatable `@rpath` install name with header padding on Apple platforms, a
  static libgcc on Linux, and a static C runtime on Windows (no VC++
  redistributable needed).
- Every library is verified before release: only `frustbite_*` exports,
  Android alignment, the glibc floor, allowed Linux dependencies, the Apple
  install name and minimum OS, and no VC++ runtime import on Windows.

## 0.0.1

Stage 1: reading.

- `Frustbite.fromFile` and `Frustbite.fromMemory` open an audio source; the
  container is detected from the content and the `format:` hint is advisory.
- `info`, `tags` and `cover`: stream description, metadata tags and embedded
  cover art.
- `waveform` (peak or RMS, merged or per channel) with bounded memory, and
  `decode` to interleaved `f32` PCM, plus `waveformAsync` and `decodeAsync`.
- Formats: MP3, AAC-LC (MP4/M4A, ADTS), ALAC, FLAC, Vorbis, Opus (Ogg and
  WebM/Matroska) and WAV.
- Native: prebuilt libraries for 12 targets, downloaded by a build hook and
  verified by SHA-256; `local_build` and `formats` user defines build from
  source.
- Web: `frustbite.wasm` backend with `Frustbite.initialize`, for JavaScript and
  dart2wasm builds.
- Known limitations: no HE-AAC (explicit SBR throws `UnsupportedFormatException`),
  no Opus in MP4, no tags for WebM, m4a and ADTS `totalFrames` includes AAC priming, ID3v1 text is Latin-1.
- Third-party license notices (including MPL-2.0 symphonia source availability) ship in `THIRD_PARTY_LICENSES.md`.
