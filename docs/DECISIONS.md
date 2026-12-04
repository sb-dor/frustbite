# Decisions

The rulings that shaped frustbite, with their status. Stage 1 rulings (R1 to
R27) were made while building the reading stage; the distribution rulings (D-A
to D-L, plus two deviations) came with distribution v2 (version 0.0.2). The editing
rulings (E-A to E-H) came with stage 2, the encoding rulings (W-A to W-H)
with the FLAC and Opus encoders of stage 3, the tag writing rulings (T-A to
T-K) with the second half of stage 3, and the web setup ruling (S-A) after it.

Status: **adopted** (in force), **superseded** (replaced by a later entry),
**lifted** (the restriction no longer applies).

## Stage 1 rulings

| ID | Ruling | Status |
| --- | --- | --- |
| R1 | Rust tests read fixtures through `CARGO_MANIFEST_DIR` (`../packages/frustbite/test/fixtures/`), not a symlink. | adopted |
| R2 | The web async work (`*Async` on the web) is done in the web task: the methods only defer to a later event-loop turn. | adopted |
| R3 | `actionlint` is clean on every workflow. | adopted |
| R4 | Browser and simulator steps are run by the controller, not by a sub-agent. | adopted |
| R5 | Rust toolchain 1.100.0, pinned in `native/rust-toolchain.toml`. | adopted |
| R6 | The author creates the GitHub repository. | adopted |
| R7 | Test fixtures of about 2.3 MB in total are acceptable in the repository. | adopted |
| R8 | No Opus in MP4 in stage 1 (Opus in Ogg and WebM is supported). | adopted |
| R9 | No seeking in stage 1. | adopted |
| R10 | `panic = "unwind"`, so a panic is caught at the FFI boundary and mapped to an error code. | adopted |
| R11 | HE-AAC with implicit SBR (and ADTS HE-AAC) cannot be detected on open, and may decode as the AAC-LC core. Documented as a limitation. | adopted |
| R12 | `source_byte_length` semantics: the size of the opened source in bytes (file size, or the length of the byte buffer). | adopted |
| R13 | `symphonia` is pinned to `=0.6.1`. | adopted |
| R14 | The pin also covers `symphonia-core`: upstream `packet.rs:340` has a trim bug, so upgrades need a manual check. Dependabot ignores both. | adopted |
| R15 | Codec features are test-gated: every test that needs a codec is compiled only with its feature. | adopted |
| R16 | The ABI version stays 1 until the first release. | adopted |
| R17 | `FrustbiteErrorCode` is exported in the public API. | adopted |
| R18 | The `format:` hint is advisory: content detection wins and a wrong hint is not an error. | adopted |
| R19 | wasm traps map to `UnknownFrustbiteException`, and the instance is poisoned after a trap. | adopted |
| R20 | The wasm bridge copies bulk data with bulk typed-array copies, not per element. | adopted |
| R21 | CSP fallback: where the page forbids `unsafe-eval`, a Rust panic under dart2wasm escapes as a raw JavaScript error. Documented. | adopted |
| R22 | Linux binaries are built on `ubuntu-22.04`, so they need glibc 2.35. | superseded by D-G (zigbuild, glibc 2.17) |
| R23 | Benchmark fairness: same inputs, same machine, native and pure-Dart packages in one table including the rows where frustbite is slower. | adopted |
| R24 | The showcase ships a demo sample. | adopted |
| R25 | Source builds work only through a git dependency, because the Rust crate is not in the pub.dev package. | lifted by D-D (the package carries `rust/`) |
| R26 | A final review runs before the release. | adopted |
| R27 | Android minimum is API 30. | adopted (lowering it is on the [roadmap](ROADMAP.md)) |

## Distribution v2 rulings

### D-A. One library file name on every target

The name comes from `OS.dylibFileName('frustbite')`: `libfrustbite.so`,
`libfrustbite.dylib` or `frustbite.dll`. The target lives only in the directory
`prebuilt/<os>-<arch>[-sim]/`. This fixes the Flutter warning about different
framework names per architecture. Status: adopted.

### D-B. Bundle the prebuilt libraries in the pub archive, do not download them

`prebuilt/` is gitignored in the repository and present in the published
archive. `prebuilt/checksums.json` maps `<target>/<file>` to its SHA-256 and the
hook verifies it. The GitHub download path (`download_asset.dart`,
`hashes.dart`, `version.dart`, the `generate_asset_hashes` tool and the
`frustbite-assets-v` tags of 0.0.1) is gone. The GitHub Release stays as the
source of the bundled files and of `frustbite.wasm`. Status: adopted.

### D-C. Hook resolution order

1. `user_defines.frustbite.library: <path>`, used as is; it must exist.
2. `source` is `auto` (default), `prebuilt`, `build` or `none`. `auto` takes the
   bundled library, else cargo if the crate is present and cargo works, else a
   `StateError` that explains the options. `none` adds no asset.
3. `formats: [...]` implies `source: build`: the prebuilt has every codec.
4. `local_build: true` is an alias for `source: build` (the workspace uses it).
5. A per-OS map such as `{default: prebuilt, linux: build}` is accepted; unknown
   keys and values are errors. As in sqlite3 3.6+ and ws.

Status: adopted.

### D-D. Crate location for the cargo path

First `<packageRoot>/rust/` (the published package), then
`<packageRoot>/../../native/` (repository checkout or git dependency). This
lifts R25: source builds work from pub.dev too, given cargo. Status: adopted.

### D-E. Cargo build in the hook

The hook runs `cargo build --release --locked` directly (not
`native_toolchain_rust`) so it controls the environment, the `--config` file and
the target directory. The target directory is
`outputDirectoryShared/cargo/<key>/`, where the key includes the Android NDK API
or the Apple deployment target, because cargo does not fingerprint those. The
built file is copied to `outputDirectory/<one file name>`. `output.dependencies`
lists the existing files only: Cargo.toml, Cargo.lock, build.rs, `src/*.rs`,
`checksums.json` and the prebuilt file. Cargo is found on `PATH`, then in
`$CARGO_HOME/bin`, then in `~/.cargo/bin`. Status: adopted.

### D-F. Linker flags live in `native/build.rs`

A user's `RUSTFLAGS` overrides config rustflags, so `build.rs` sets them:
Android `-Wl,-z,max-page-size=16384`; macOS and iOS `-headerpad_max_install_names`
and `-install_name @rpath/libfrustbite.dylib`; Linux `-static-libgcc`. Windows
MSVC links the C runtime statically (`+crt-static`). The Android rustflags left
`.cargo/config.toml`. Status: adopted (see the deviation below for Windows).

### D-G. Linux binaries are built with `cargo zigbuild` against glibc 2.17

`--target x86_64-unknown-linux-gnu.2.17` instead of an `ubuntu-22.04` build
(glibc 2.35). Documented minimum: glibc 2.17. Supersedes R22. Status: adopted.

### D-H. `tool/verify_native.sh <file> <target>` runs in CI after every build

It fails on: an exported symbol not prefixed `frustbite_` (plus an expected
count); Android LOAD segments not aligned to 16 KB; Linux needing glibc newer
than 2.17 or a `NEEDED` library outside an allow-list; an Apple install name
other than `@rpath/libfrustbite.dylib` or a minos below the target minimum; a
Windows import of `VCRUNTIME*` or `MSVCP*`. Status: adopted.

### D-I. Release and publish chain

A tag `frustbite-v<version>` (renamed from `frustbite-assets-v...`) builds and
verifies the 12 targets and the wasm, then creates the GitHub Release with the
12 libraries, `frustbite.wasm`, `THIRD_PARTY_LICENSES.md` and `checksums.json`.
CI also stages the package and runs `dart pub publish --dry-run` on the staged
copy, on pull requests too. Publishing stays manual, by the author.
`tool/stage_package.dart (--from-dir <dir> | --from-release <tag>) --out <dir>`
builds the staged package outside the repository (see the deviation below for
what `--from-release` checks). It fails with fewer than 12 libraries (and,
since S-A, without `frustbite.wasm`).
`tool/check_pubignore.dart` checks the staged `.pubignore` keeps `prebuilt/` and
`rust/` and drops `rust/target/`. Status: adopted.

### D-J. Version 0.0.2

The package is not on pub.dev yet. The CHANGELOG `## 0.0.2` describes the
distribution change. PR #4 (hashes for 0.0.1) is superseded by D-B. Status:
adopted.

### D-K. iOS privacy manifest

`nm -u` on the iOS libraries (`ios_arm64`, `ios_sim_arm64`, `ios_sim_x86_64`)
shows two required-reason imports, `stat` and `fstat`, both file timestamp
category (Rust `std::fs` opening a file and reading its size). None of
`lstat`, `fstatat`, `getattrlist`, `fgetattrlist`, `getattrlistbulk`,
`mach_absolute_time`, `statfs`, `fstatfs`, `statvfs` or `fstatvfs` is imported.
A pure Dart package cannot ship a `PrivacyInfo.xcprivacy`, so the README and the
getting-started page tell an app to declare
`NSPrivacyAccessedAPICategoryFileTimestamp` with `C617.1` (files in the app
container) and/or `3B52.1` (files the user picked). `0A2A.1` is for SDK wrappers
and is not recommended. Status: adopted. Re-run `nm -u` when the dependencies
change.

### D-L. Docs, roadmap and tasks

This file, `docs/ROADMAP.md`, `mise.toml`, and the README and docs pages
(distribution, offline builds, `source`/`library`/`formats`, glibc 2.17, the
privacy manifest). Status: adopted.

### Deviation: the staged `rust/cargo-config.toml`

D-F put the Windows `+crt-static` tables in `native/.cargo/config.toml`. pub
drops hidden files from the archive, so the staged package carries them as the
visible `rust/cargo-config.toml`, and the hook passes it to cargo with
`--config`. In the repository, the crate's own `.cargo/config.toml` applies.
Status: adopted.

### Deviation: `--from-release` checks its source

D-I had `--from-release <tag>` take the release libraries only. The staged
Dart and Rust sources come from the working tree, so the command also checks
that the tag exists, that `HEAD` is the tag's commit, that the tree is clean,
that the version matches `pubspec.yaml`, and that the downloaded libraries match
the release's `checksums.json`. Status: adopted.

### Deviation: the staged crate is trimmed for source builds

The repository's `native/rust-toolchain.toml` lists clippy, rustfmt and 13
targets, which a source build from pub.dev would install (hundreds of MB, and
possibly past the hook's 5-minute rustup timeout). The stager writes
`rust/rust-toolchain.toml` with the same `channel`, `profile = "minimal"` and
no components or targets, and appends an empty `[workspace]` table to
`rust/Cargo.toml` so cargo does not refuse a pub cache under someone's
workspace. The hook then runs `rustup toolchain install --no-self-update` and
`rustup target add <triple> --toolchain <channel>`, both best effort with the
same timeout; cargo reports real problems. Status: adopted.

### Deviation: release binaries carry no build machine paths

CI builds with `tool/build.dart --release-paths`, which remaps the home,
rustup, cargo and checkout directories with `--remap-path-prefix` through
`CARGO_ENCODED_RUSTFLAGS` (repeating the Windows `+crt-static` flag, since the
variable replaces the config's rustflags). Only CI-built libraries are staged
for publishing. The local `aarch64-linux-gnu-gcc` linker table left
`native/.cargo/config.toml`; `tool/build.dart` sets the linker through the
environment for a plain arm64 Linux cross build. Status: adopted.

## Stage 2 rulings (editing)

The design is in
[superpowers/specs/2026-11-26-frustbite-stage2-editing-design.md](superpowers/specs/2026-11-26-frustbite-stage2-editing-design.md).

### E-A. One render call with a JSON operation list

`frustbite_render` and `frustbite_render_wav` take the operations as a UTF-8
JSON array (`{"op": "trim", ...}`, serde internally tagged, unknown operations
and fields rejected) plus an array of extra handles that `append` and `mix`
refer to by index. New operations add JSON tags, not C signatures, and the FFI
and wasm backends pass the same bytes. Rejected: a `#[repr(C)]` operation array
(layout duplicated by hand for wasm, changes with every parameter) and one call
per operation (the PCM would cross the boundary each step). Status: adopted.

### E-B. The rendered result is a float32 WAV handle

`render()` returns a normal handle opened from an in-memory 32-bit float WAV,
so the whole API (info, waveform, decode, another edit, toWav) works on it with
no new source type, and chained renders lose no precision. For that the WAV
demuxer and PCM decoder are always compiled in, even when `formats` leaves out
`wav`. Status: adopted.

### E-H. Limits that fail before allocating

The review of the branch found that a crafted header could exhaust memory. A
source rate outside 1 kHz to 768 kHz cannot be resampled (also when `append` or
`mix` converts it): `UnsupportedFormat`, because rubato's FFT buffers grow with
the rate ratio. An operation that would grow the result past what a 16-bit WAV
holds (`u32::MAX / 2` samples) fails with `InvalidParameter` before it
allocates. Status: adopted.

### E-C. WAV writing comes with stage 2

Without an encoder an edit could not be saved, so WAV (16-bit, 24-bit, 32-bit
float) is written by hand in `native/src/wav.rs` (no dependency). Integer
formats use `round(x * 2^(n-1))`, clamped, so a WAV of the same depth round
trips unchanged. FLAC and Opus encoders stay in stage 3. Status: adopted.

### E-D. Resampling with rubato's synchronous FFT resampler

`rubato` 5.1 (MIT OR Apache-2.0, pure Rust, builds for wasm32), `Fft` with
`process_all`, which trims the resampler delay. It adds realfft/rustfft and a
few small crates and grows each native library by about 0.5 MB (macOS arm64:
2.47 MB to 3.0 MB; wasm: 2.3 MB to 2.65 MB). A hand-written windowed sinc was
the alternative: no dependency, but slower and ours to tune. Status: adopted.

### E-E. Semantics of the operations

Operations run in order on the current PCM. `append` and `mix` convert the
other source to the current format (channels: average to mono, duplicate from
mono, else channel `i` from `i % n`; then the rate). Fades are linear,
crossfades equal-power (sin/cos). `mix` has no limiter; integer WAV output
clamps. `toStereo` from more than two channels keeps the first two.
`trimSilence` and `detectSilence` test every channel against the threshold.
Status: adopted.

### E-F. `detectSilence` streams; it takes milliseconds as `u32`

It runs over `PacketDecoder` without keeping the PCM. The minimum duration is a
`u32` in milliseconds and the threshold an `f32`: `u64` parameters become
`BigInt` in JavaScript, which the wasm backend would have to special-case. The
result is microseconds as `u64` pairs, freed with the new `frustbite_free_u64`.
Status: adopted.

### E-G. ABI version 2; 16 exports

The Dart package needs the new symbols, so a 0.0.2 library must be refused:
`FRUSTBITE_ABI_VERSION` and `frustbiteAbiVersion` are 2, and
`tool/verify_native.sh` expects 16 exports. The iOS libraries still import
only `stat` and `fstat` among the required-reason APIs (`nm -u` rechecked, D-K
unchanged). Status: adopted.

## Stage 3 rulings (encoding)

The design is in
[superpowers/specs/2026-11-29-flac-opus-encoding-design.md](superpowers/specs/2026-11-29-flac-opus-encoding-design.md).

### W-A. One entry point with an `AudioOutput`, one export with JSON

`encode`, `encodeAsync`, `saveAs` and `saveAsAsync` on `Frustbite` and
`AudioEdit` take a sealed `AudioOutput` with one class per format, each holding
only its own settings. The core gets one new export,
`frustbite_render_encoded`, that takes the output settings as UTF-8 JSON, as
operations already are (E-A). A new format adds a JSON tag, not a method or an
export. Methods per format and saving by file extension were rejected. Invalid
settings throw `ArgumentError` when `encode` or `saveAs` is called. `toWav` and
`saveWav` stay as they were. Status: adopted.

### W-B. FLAC through `libflac-rs`

`libflac-rs` 0.143.1 (BSD-3), pinned exactly, under the `flac` feature. It has
no dependencies and no `unsafe`, writes a valid MD5, builds for wasm with
identical bytes, and its size is within a few percent of ffmpeg's level 5.
`flacenc` (its default features start threads) and `rusty_flac` (traps on wasm
in its default build) were rejected. Levels 0 to 8 (default 5), 16 or 24 bit,
up to 8 channels; samples are quantized with the rounding and clamping of
`wav.rs`. Status: adopted.

### W-C. Opus encoding with `opus-pure`, Ogg from its own writer

`opus-pure` 0.2.5, already the decoder and still pinned, also encodes. In the
spike its quality matched libopus (speech at 24 kbps: SNR 12.78 against
12.81 dB), and its Ogg writer is the only one that gets pre-skip, granule
positions and the end trim right, so the decoded length equals the source.
`ruopus` (slower, loses everything above 12 kHz, cuts the end), `rusty-opus`
and `opus-rs` were rejected. The vendor string is `frustbite`. Status: adopted.

### W-D. Opus is always encoded at 48 kHz

48 kHz is the rate Opus decoders output and CAF states. A source at another
rate is resampled first with the existing rubato path (E-D): simpler, and one
CAF layout. Encoding 16 kHz speech directly would save only some CPU. Frames
are 20 ms. Status: adopted.

### W-E. Two presets, voice and music

Voice: mono, 24 kbps, speech (VOIP) mode. Music: the source's channels up to 2,
96 kbps, music mode. Both: complexity 10, VBR on, Ogg. Each takes overrides for
`bitrate` (6 000 to 510 000), `container`, `complexity` and `vbr`, and music
takes `channels`. The names follow the two jobs people asked for. Status:
adopted.

### W-F. Opus in CAF, written by frustbite, for iPhone

Apple plays Opus in CAF through `AVAudioFile`, `AVAudioPlayer` and `AVPlayer`
(checked on the iOS 26.5 simulator with frustbite's own files). Opus in Ogg
plays through `AVPlayer` only: `AVAudioPlayer` rejected a stereo music file,
and older iOS versions are undocumented. Opus in MP4 plays through `AVPlayer`
only, and WebM not at all. So the advice is CAF for an iPhone without extra
apps and Ogg everywhere else. The layout is the one `afconvert` writes: `desc`,
a 28-byte `kuki` (a 24-byte cookie plays in `AVPlayer` only), `chan`, `pakt`
with the priming and remainder frames, then `data`. `opus-pure`'s own CAF
writer differs (no `kuki`, `pakt` after `data`), so `caf.rs` writes it. frustbite
also reads Opus in CAF, `afconvert` output included, through symphonia's `caf`
demuxer (MPL-2.0). Status: adopted.

### W-G. More than two channels

Opus here has one or two channels (no channel-mapping family 1). A source with
more than two channels encodes to mono (the voice preset or `channels: 1`),
which averages all channels. Stereo Opus from it fails with `UnsupportedFormat`,
because the existing many-to-two conversion keeps two channels and drops the
rest, the centre included. FLAC takes up to 8 channels as they are. Status:
adopted.

### W-H. ABI version 3; 17 exports; no new features

The new export and the new container value need a new ABI: `FRUSTBITE_ABI_VERSION`
and `frustbiteAbiVersion` are 3, and `tool/verify_native.sh` expects 17 exports.
Error code 7 is `EncodingError` (`EncodingException` in Dart); container 7 is
`Caf` (`AudioContainer.caf`). The `flac` feature also pulls `libflac-rs` and
the `opus` feature also enables the encoder and CAF, so there are no new
feature names; a build without a feature gives `UnsupportedFormat` for that
output. Each native library grows by about 0.4 MB. Encoding works in memory;
streaming is stage 4. Status: adopted.

## Stage 3 rulings (tag writing)

The design is in
[superpowers/specs/2026-11-30-tag-writing-design.md](superpowers/specs/2026-11-30-tag-writing-design.md).
The author delegated every technical choice; these are the builder's calls.

### T-A. Tags at save time, and retagging in memory and on disk

`encode`, `encodeAsync`, `saveAs` and `saveAsAsync` (on `Frustbite` and
`AudioEdit`) take optional `tags` and `cover`. Existing files are retagged with
`Frustbite.writeTags(bytes, tags, {cover, removeCover, format})`, which returns
new bytes and works on the web, and
`Frustbite.writeTagsToFile(path, tags, {to, inPlace, cover, removeCover, format})`,
which writes a new file (`to`) or the file itself (`inPlace: true`); each has
an async form. The file forms throw `UnsupportedError` on the web, as `saveAs`
does. The file work happens in Rust (`frustbite_write_tags_file`), so the file
never passes through Dart memory, and MP3, AAC and FLAC are not read whole at
all. Rejected: tags at save time only (apps
could not fix the files users already have), and file forms that read the file
into Dart and call the bytes form (the file size in memory twice). Status:
adopted.

### T-B. The 11 fields are written exactly; nothing is copied at save time

A retag writes the 11 fields of `AudioTags` as given, so a null field is
removed. A field whose value equals what reading reports from a tag is left
untouched in that tag, with all its items: extra values (`TCON` `Rock\0Pop`, a
second Vorbis `GENRE`) and the full date behind an unchanged year (`TDRC`
`2019-05-12`, Vorbis `DATE`, MP4 `©day`, CAF `year`); so read, `copyWith`,
write changes only what was changed. Items outside the 11 fields (lyrics,
ReplayGain, custom keys) stay, and so do described comments: `comment` is read
and written only from comments without a description, because lofty maps every
ID3v2 `COMM` frame to the comment key and the described ones (`iTunSMPB`
gapless data, `iTunNORM`, MusicMatch) belong to other programs. At save time
the file gets exactly the given tags and cover and nothing is copied from the
sources: an edit may join several, and copying is one argument (`tags:
song.tags, cover: song.cover`). `AudioTags` gains `copyWith` (a null argument
keeps the value), `==` and `hashCode`. The showcase saves with the source's
tags and cover. Status: adopted.

### T-C. Cover: keep, set or remove

With neither `cover` nor `removeCover` the pictures stay. `cover` replaces the
first front cover (further front covers go) and keeps other pictures; a tag
without a front cover gets one added. MP4 pictures have no type, so there the
first picture is replaced. `removeCover: true` removes every picture. Both
together is an `ArgumentError`. Only the front cover is managed: a cover is
large, and keeping it by default spares callers from passing it back. Status:
adopted.

### T-D. Validation in Dart, before any native call

Blank strings count as null; a string with U+0000 is rejected (it breaks RIFF
`INFO` and CAF). `year` is 1 to 9999; `track`, `trackTotal`, `disc` and
`discTotal` are 1 to 65535 (the MP4 limit). The cover must be non-empty, of an
`image/...` MIME type or `application/octet-stream`; the subtype is non-empty
printable ASCII without spaces, because ID3v2 stores the type as NUL-terminated
Latin-1 and a NUL in it would silently corrupt the picture. The reader's output is
always valid writer input, so `saveAs(..., tags: song.tags, cover: song.cover)`
cannot fail validation: it reports null for a year above 9999 and a track or
disc number or total above 65535 (as for 0), cuts text at a NUL, and sniffs an
untyped cover as PNG, JPEG, GIF, BMP, WebP (`RIFF....WEBP`) or TIFF (`II*\0`,
`MM\0*`), else `application/octet-stream`. MP4 stores a type code for JPEG,
PNG, GIF and BMP only; another cover goes in untyped and reads back by its
bytes. `writeTagsToFile` needs exactly one of `to` and `inPlace: true`, and
`to` equal to `path` is rejected, pointing to `inPlace`. That comparison uses
normalised absolute paths only (no `dart:io` on the web): a symlink or a
different letter case is not detected, and the write then happens in place,
still atomically. Rust checks the request again (`InvalidParameter`) and trims
the strings it writes. Status: adopted.

### T-E. One tag flavour per format; every tag present is updated

MP3 and AAC (ADTS) get ID3v2.4, MP4/M4A `ilst` and `covr`, FLAC Vorbis comments
and a `PICTURE` block, and Ogg (Opus and Vorbis) Vorbis comments and
`METADATA_BLOCK_PICTURE`, all through `lofty` 0.25.5. In a file with several
tags (ID3v1, ID3v2 and APE in one MP3) every tag present gets the fields, and
the format's primary tag is created when missing, so no stale value survives in
a secondary tag. WAV always gets both an ID3v2 `id3 ` chunk (which holds the
cover) and RIFF `INFO`, a missing one created, because players differ in which
they read. lofty is used only when the data starts with a known signature or an
ID3v2 tag (or the hint says MP3, ADTS or MP4): otherwise it searches for a
frame sync and would put ID3 on WebM or random bytes. An MP3 with junk before
its first frame and no ID3 tag therefore needs `format: AudioContainer.mp3`.
(lofty 0.25.5 parses an MP4 only with `ftyp` first, so a hinted MP4 without it
is a `DecodingError`.) An ID3v2 tag in a FLAC file is the exception to "every
tag": lofty reads it but does not rewrite it, so its stale values stay, a field
removed from the Vorbis comments may still read from it, and `removeCover`
leaves its picture. The docs say so. Choosing the ID3 version or flavour was
left out. Status: adopted.

### T-F. Opus in CAF: the `info` chunk, written by frustbite

lofty has no CAF, so `caf_tags.rs` reads and writes the `info` chunk (`opus`
feature). It maps `title`, `artist`, `album`, `genre`, `comments`, `year` and
`track number` (`N` or `N/T`) to Apple's keys, plus `album artist` and `disc
number` (`N` or `N/T`) as extra keys, and keeps foreign keys byte for byte, as
well as the entries of a field written back unchanged (T-B). An `info` chunk
over 16 MB (lofty's default allocation limit) is not read (no tags) and not
rewritten (`DecodingError`). A spike on an `afconvert` file showed that
`AudioFileGetProperty(kAudioFilePropertyInfoDictionary)` and
`AVURLAsset.loadMetadata` return every key, Cyrillic included, and that Apple
reads only the first `info` chunk. So a write replaces the first chunk (later
ones are dropped) or inserts one before `data`, which keeps a `data` chunk of
unknown size last. CAF has no standard picture chunk, so `cover` and
`removeCover` do nothing there. Reading CAF tags is new; `cover` stays null. A
macOS test reads the written tags back with `afinfo -i`. Track and disc numbers
of 0 now read as null in every format, as a year of 0 already did. Status:
adopted.

### T-G. The file form is atomic

`writeTagsToFile` creates `.<name>.frustbite-<16 hex>.tmp` exclusively in the
destination's folder, copies the source into it, retags it, syncs it, gives it
the source's permissions and renames it over the destination; `inPlace` is the
same with the destination equal to the source. On an error the temporary file
is removed and the destination is untouched. A symlink destination is resolved
first, so the target is replaced and the link stays a link. A read-only
destination (in place, or `to` an existing read-only file) is left alone with
`IoError`; a copy of a read-only source works and keeps its mode. On unix the
temporary file is created with mode 0600, so it is never more readable than the
source; on Windows the read-only attribute of a temporary file whose rename
failed is cleared so it can be removed. The rename makes a new file, so hard
links, extended attributes and the owner and group are not carried over: the
new file belongs to the user who writes it. Status: adopted.

### T-H. Bounded memory only where lofty gives it

`lofty` 0.25.5 moves data in 64 KB steps for ID3v2 in MP3/AAC and for FLAC,
but reads MP4/M4A, WAV and Ogg into memory (CAF is read whole by
`caf_tags.rs`). Own streaming writers (moving `moov` and fixing chunk offsets,
re-paging Ogg) would be the largest part of the work; they belong with
streaming in stage 4. The docs say so. Status: adopted.

### T-I. Open handles are not refreshed

A `Frustbite` caches its tags, cover and info. After a write, a handle opened
before still returns the old tags; its audio is unchanged, so decoding stays
correct. Open a new handle to see the new tags. A registry of open handles
would buy little. Documented on `writeTagsToFile`. Status: adopted.

### T-J. Errors: the existing codes

Matroska/WebM, unknown data and an empty file are `UnsupportedFormat` (the
writer is picked by the first bytes, so corrupt data whose start is damaged
lands here too); recognised input that cannot be parsed (truncated, hostile, or
a lofty panic while parsing, applying the fields or saving, caught as in
reading) is `DecodingError`, as are empty bytes given to `writeTags` (checked
in Dart); an empty path is `InvalidPath`; a lofty write failure on a parsed
file is `EncodingError`; file system errors (missing source or folder,
read-only destination, a failed rename) are `IoError`. No new error code. A
0-frame FLAC cannot be reopened by frustbite, tagged or not (the decoder
limitation known since 0.1.0 stays). Status: adopted.

### T-K. ABI version 4; 19 exports; no new features or dependencies

Two exports take the request as JSON (`{"tags": {...}, "cover":
"keep"|"set"|"remove", "coverMime", "format"}`, unknown keys rejected), as the
edit and output settings do (E-A, W-A): `frustbite_write_tags` returns new
bytes (also in wasm), and `frustbite_write_tags_file` writes a file (native
only). `FRUSTBITE_ABI_VERSION` and `frustbiteAbiVersion` are 4, and
`tool/verify_native.sh` expects 19 exports. Tag writing comes with the existing
`lofty` dependency and CAF tags with the `opus` feature: no new Cargo feature
and no new dependency. The code is in `native/src/tag_write.rs` and
`native/src/caf_tags.rs`. Save time is composed in Dart (encode, then
`writeTags` on the bytes); `render_encoded` is unchanged. Status: adopted.

## Web setup

### S-A. The package carries `frustbite.wasm`; `dart run frustbite:setup_web` copies it

Build hooks cannot add files to a web build, so a web app has to serve
`frustbite.wasm` itself. Until now the user downloaded it from the GitHub
Release of their version by hand, and only the docs site said so. Now:

- the staged package carries the module as `prebuilt/web/frustbite.wasm`, and
  `prebuilt/checksums.json` lists it under `web/frustbite.wasm` (about 3.4 MB
  more in the package; no native app gets it, the hook picks only its own
  library). `tool/stage_package.dart` takes it from `<dir>/frustbite.wasm`
  (`--from-dir`) or the release asset `frustbite.wasm` (`--from-release`, checked
  against the release's `checksums.json`), and fails without it; the CI stage
  job downloads the `wasm` artifact for it. `tool/check_pubignore.dart` checks
  the file is published;
- `bin/setup_web.dart` (`dart run frustbite:setup_web [--out <path>]`, logic in
  `lib/src/setup_web.dart`) copies it from the resolved package into
  `web/frustbite.wasm` of the app after checking its SHA-256, leaves an
  identical file alone, replaces another version's, and writes through a
  temporary file and a rename. Without `web/` (and without `--out`) it fails
  and says how to add web support; a path or git dependency, which has no
  `prebuilt/`, gets the `tool/build_wasm.dart` instructions;
- `--out` takes a file path, or a directory (existing, or ending with a
  separator) that gets `frustbite.wasm`; write errors are reported without a
  stack trace, and the temporary file never stays;
- the CI build of the released module uses `tool/build_wasm.dart
  --release-paths` (the remapping of `tool/build.dart`, see "Deviation: release
  binaries carry no build machine paths"), since the module
  is now published on pub.dev; `build_wasm.dart` builds with `--locked`;
- `initialize` fetches the default `frustbite.wasm` by a relative URL, so it
  resolves against the document's base URL (`<base href>`) rather than
  `Uri.base`: a deep link of a Flutter app with path URLs used to look for
  `/route/frustbite.wasm`. A rejected fetch (network, CORS, scheme) is now a
  `StateError` too. Every error of a module loaded from a URL (rejected fetch,
  HTTP error, failed instantiation, no ABI export, ABI mismatch) carries the
  hint to run the command and a link to the WebAssembly guide.

Considered and rejected: downloading the module from the GitHub Release in the
command (needs the network and GitHub at build time, and a release asset can
change after publishing, while the pub.dev package cannot); embedding the
module in the Dart code (about 4.5 MB more JavaScript, not cacheable on its
own); loading it from a CDN by default (a third party in every page load).
The release still carries `frustbite.wasm` for manual download. No ABI change.
Status: adopted.

### S-B. Downloads on the web: `downloadWav` and `downloadAs`

A page cannot write files, so `saveWav` and `saveAs` throw `UnsupportedError`
on the web, and every web app had to write the same download code. The
package now has their web counterparts, `downloadWav(fileName, {format})` and
`downloadAs(fileName, output, {tags, cover})`, with async forms, on
`Frustbite` and `AudioEdit`:

- separate names, not `saveWav` downloading on the web: a download takes a
  file name, not a path, the browser picks the folder, and nothing reports
  whether the user kept the file, so one call with two meanings would mislead;
- the file name is used as given, like the path of `saveAs`; an empty one is
  an `ArgumentError` before anything is encoded. The media type is
  `output.mimeType` (`audio/wav` for `downloadWav`);
- on native platforms they throw `UnsupportedError` before any other check,
  as `fromFile` does on the web;
- the download is a `Blob`, an object URL and a click on an `<a download>`,
  through `dart:js_interop` in `lib/src/web/download.dart`, so the package
  takes no `package:web` dependency. The object URL is revoked after a minute,
  not at once, since some browsers read the blob after the click returns;
- browser tests replace the anchor click and check the name, the media type
  and the bytes; the download was also tried for real in Chrome with a
  Flutter web build.

Considered and rejected: a guide only, with the code left to each app (every
app writes the same 15 lines), and `saveWav` downloading on the web (above).
No ABI change, no new dependency. Status: adopted.
