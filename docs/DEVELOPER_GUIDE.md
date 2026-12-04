# frustbite: developer guide

Русская версия: [DEVELOPER_GUIDE.ru.md](DEVELOPER_GUIDE.ru.md).

This guide is for people who write Dart/Flutter but **do not know Rust** and have never
connected native code to Dart. After reading it, you will understand how
frustbite works as a whole: what the Rust core does, how Dart calls it, where
the app gets the library from, and how everything is built, tested and released.

First comes the big picture, then the basics of Rust and FFI, then each layer
of the project on its own, then ready-made recipes for typical tasks.

---

## Contents

1. [The big picture in 2 minutes](#1-the-big-picture-in-2-minutes)
   - [1.1. Why frustbite](#11-why-frustbite)
   - [1.2. Audio formats: WAV, FLAC, Opus, MP3, AAC](#12-audio-formats-wav-flac-opus-mp3-aac)
2. [The minimum Rust you need for this project](#2-the-minimum-rust-you-need-for-this-project)
3. [How Dart talks to Rust (FFI)](#3-how-dart-talks-to-rust-ffi)
4. [One call from start to finish: `decode()`](#4-one-call-from-start-to-finish-decode)
5. [Build hooks: where the app gets the library](#5-build-hooks-where-the-app-gets-the-library)
6. [Repository map](#6-repository-map)
7. [The Rust core, module by module](#7-the-rust-core-module-by-module)
8. [The Dart package, file by file](#8-the-dart-package-file-by-file)
9. [Web: the same Rust, but in WebAssembly](#9-web-the-same-rust-but-in-webassembly)
10. [Building for 12 platforms](#10-building-for-12-platforms)
11. [Tests and checks](#11-tests-and-checks)
12. [Recipes](#12-recipes)
13. [Release and publishing](#13-release-and-publishing)
14. [Common problems and debugging](#14-common-problems-and-debugging)
15. [Glossary](#15-glossary)
16. [Further reading](#16-further-reading)

---

## 1. The big picture in 2 minutes

frustbite is a Dart package that reads and edits audio files. It
reads file information, tags, cover art, the waveform and "raw" audio
(PCM). It can trim, join, mix, apply fades,
normalize, change the sample rate and save the result as WAV, FLAC or Opus, and it writes
tags and cover art, both into the files it saves and into existing files. All the heavy work
(parsing formats, decoding and editing) is written in **Rust**, because
it is much faster than pure Dart.

**What frustbite does not do** (the same list is in the README on pub.dev, in the
"What frustbite does not do" section):

- **it does not play audio.** For that, use a player package (`audioplayers`,
  `just_audio`, `media_kit`) and give it the bytes from `toWav()`. This way, iOS
  can play even Opus and Vorbis, which the system cannot play on its own;
- it does not record audio from the microphone;
- it does not write MP3 or AAC: the output is WAV, FLAC or Opus (the tags of
  existing MP3 and AAC files can be changed). Why, and what comes next, is in
  section 1.2;
- it does not open URLs: you need to download the file yourself first.

The package itself does not depend on other Dart packages, and it must stay that way. A
player of our own will come later as a **separate package** (for example `frustbite_player`)
on the same Rust core. It is listed in `docs/ROADMAP.md` and must not pull
dependencies into `frustbite`.

```text
┌──────────────────────────── Your Flutter / Dart app ───────────────────────────┐
│                                                                                │
│   final audio = Frustbite.fromFile('song.mp3');                                │
│   audio.info / audio.tags / audio.waveform() / audio.decode() / audio.edit()   │
│                                                                                │
└───────────────────────────────┬────────────────────────────────────────────────┘
                                │  plain Dart API (lib/frustbite.dart)
┌───────────────────────────────▼────────────────────────────────────────────────┐
│ Dart package  packages/frustbite                                               │
│   Frustbite (frustbite_base.dart)                                              │
│        │                                                                       │
│        ├── backend_native.dart ── dart:ffi ──┐   (Android, iOS, macOS,         │
│        │                                     │    Linux, Windows)              │
│        └── web/backend_web.dart ── JS ───────┼──┐ (browser)                    │
└──────────────────────────────────────────────┼──┼──────────────────────────────┘
                                               │  │
                   C ABI (frustbite_* functions)  WebAssembly (the same functions)
                                               │  │
┌──────────────────────────────────────────────▼──▼──────────────────────────────┐
│ Rust core  native/  →  libfrustbite.dylib / .so / frustbite.dll / .wasm        │
│   ffi.rs  →  probe, decode, waveform, tags, edit, wav, silence, encode,        │
│              tag_write, caf_tags (.rs)                                         │
│                 │                                                              │
│                 └── libraries: symphonia, opus-pure, libflac-rs, lofty, rubato │
└────────────────────────────────────────────────────────────────────────────────┘
```

Three main ideas:

1. **Rust compiles to an ordinary native library** (`.so`, `.dylib`, `.dll`)
   and exposes C-style functions: `frustbite_open_memory`,
   `frustbite_decode` and so on.
2. **Dart calls these functions through `dart:ffi`.** FFI stands for Foreign Function Interface,
   that is, an "interface to foreign functions". The wrappers around them are generated automatically.
3. **The build hook** (`hook/build.dart`) puts the right library into the app
   when the app is built. Prebuilt binaries ship inside the package, and if
   the needed one is missing, the hook builds it from source with `cargo`.

### 1.1. Why frustbite

The same text in English is in the package README, section "Why frustbite".

Playing audio in Flutter is easy. Doing anything else with it is hard:
getting the duration and tags, drawing a waveform, trimming, converting to another
format. Until now, people almost always used FFmpeg for this:

- **FFmpegKit**, the usual FFmpeg wrapper for Flutter, was retired in 2025
  (community forks remain);
- FFmpeg adds tens of megabytes to an app, does not work in the browser, and
  its license is LGPL or GPL;
- the other way is a separate plugin for each task, often for Android and iOS only.

frustbite does all of this in one package:

- one Dart API on Android, iOS, macOS, Windows, Linux and in the browser;
- a native library of about 2–4 MB per platform;
- MIT license and no dependencies on other Dart packages;
- pure Dart, so it also works on the server and in CLI tools, not only in Flutter.

In short: **"ffmpeg for Dart" without ffmpeg**.

Where it is really needed:

| Task | What frustbite gives you |
|---|---|
| Voice messages in a messenger | waveform for the "bars", duration |
| Podcast or music app | tags, cover art, duration without playback; waveform for seeking |
| Speech recognition (Whisper and similar) | they need 16 kHz mono WAV: `edit().toMono().resample(16000).toWav()` |
| Trimming before upload (social networks, ringtones) | trim, fades, normalization right on the device |
| Audio editor | joining with a crossfade, mixing, silence removal |
| Opus or Vorbis on iOS | convert to WAV and give it to any player: iOS does not play them from Ogg/WebM on its own |
| Server-side processing | the same code in a Dart backend |

### 1.2. Audio formats: WAV, FLAC, Opus, MP3, AAC

The same text in English is in the package README, section "Output formats: WAV, FLAC,
Opus, MP3 and AAC". frustbite can **read** all of these formats. For now, it can
**save** to WAV, FLAC and Opus (`encode` and `saveAs`); MP3 and AAC are not written.

| Format | Compression | One minute of stereo | Quality | Plays everywhere? |
|---|---|---|---|---|
| **WAV** | none | about 10 MB | original | yes |
| **FLAC** | lossless | about 5–6 MB | original | almost everywhere |
| **MP3** | lossy | about 1 MB (128 kbps) | good | yes |
| **AAC** | lossy | about 1 MB | better than MP3 | yes |
| **Opus** | lossy | about 0.2–0.7 MB | best per kilobyte | Android, browsers, most apps; on Apple, in a CAF file |

**WAV** is uncompressed audio. The file has a 44-byte header ("stereo, 44100 Hz,
16 bit"), followed by plain numbers in a row: left, right, left, right… There are
44,100 pairs for each second, and each number is the loudness at a tiny fraction
of a second.

```text
┌──────────────────────┬──────────────────────────────────────────┐
│ header, 44 bytes     │ sound: numbers in a row                  │
│ "stereo, 44100 Hz,   │ left, right, left, right, …              │
│  16 bit"             │ (44,100 pairs of numbers per second)     │
└──────────────────────┴──────────────────────────────────────────┘
```

- **16-bit WAV plays almost everywhere:**
  - iPhone, Android, macOS, Windows, Linux;
  - all browsers;
  - `audioplayers`, `just_audio`, `media_kit`.

  This is what `toWav()` and `saveWav()` write by default (`WavFormat.pcm16`).
  24-bit and float WAV are studio formats, and simple players or old
  devices sometimes cannot play them.
- **MP3 to WAV** takes one line:
  `Frustbite.fromFile('song.mp3').saveWav('song.wav')`. The same works for any
  format that frustbite reads. The quality **does not improve**: what the
  MP3 lost during compression is gone. And the file becomes about 10 times larger.
  So WAV is good as an intermediate step: to give to a player, to feed to a
  speech model, to save an edit result without new losses.

**FLAC** is "WAV in a ZIP archive": lossless compression. The file is about half the size of
WAV, and unpacking gives back exactly the same numbers, bit for bit. It is used for
high-quality music (Qobuz, Tidal, Bandcamp) and archives. It plays on
Android, Windows, Linux, macOS, on iOS since iOS 11 and in all major browsers.

**Opus** is a modern lossy codec made for the internet (2012).
It gives the best quality per kilobyte: at 64–96 kbps it sounds roughly like MP3 at
128 kbps and above, and speech is clear already at 16–24 kbps. It is used in
WhatsApp and Telegram voice messages, in Discord, Zoom and WebRTC calls, and in
YouTube audio. The format is free, with no patents. The downside: Apple plays it only
in some containers. frustbite writes Opus in two: **Ogg** (the standard one: Android,
browsers, Telegram, WhatsApp, VLC) and **CAF** (Apple's container; it plays on an iPhone
through every API). Details are in section 8.1.

**Why WAV first:**

1. **No encoder needed.** WAV writing is done by hand in `native/src/wav.rs`:
   about 130 lines of code without tests, with no dependencies at all. Decision E-C in
   `docs/DECISIONS.md`.
2. **No losses.** You can edit and re-save the result as many times as
   you like, and it does not degrade. That is why `render()` keeps the result in memory
   as a float32 WAV (decision E-B), and all `Frustbite` methods work on it
   without a separate type.
3. **It plays everywhere.** Hence the advice in the README: for playback, give the
   player `toWav()`.

Downsides of WAV: large size and a 4 GB limit (about 6.7 hours of 16-bit stereo).
So operations that would grow the result beyond the limit fail with
`InvalidParameter` before any memory is allocated (decision E-H).

**Why you cannot save to MP3 or AAC:**

1. **An encoder is hard to write.** To *read* a format, you need a decoder, and we
   already have one (symphonia). To *save*, you need an encoder, and that is much
   harder: it models human hearing and throws away what cannot be heard. LAME,
   the reference MP3 encoder, was refined for more than 20 years.
2. **Existing encoders do not meet the core's rules.** Dependencies must be
   pure Rust, so that the core builds for 12 platforms and for wasm, and they must have
   an MIT, Apache, BSD, Zlib or MPL license (see `AGENTS.md`). What exists today:

   | Format | Encoder | Language | License | Problem |
   |---|---|---|---|---|
   | MP3 | LAME | C | LGPL | C cannot be built for wasm; LGPL is inconvenient, especially on iOS |
   | MP3 | `shine-rs` | Rust | LGPL | license; quality worse than LAME |
   | MP3 | `rusty_mp3` | Rust | ? | new, maturity unknown |
   | AAC | `fdk-aac` | C | custom, non-free | C and the license |
   | AAC | `libxaac` | C | Apache | C, cannot be built for wasm |
   | AAC | pure Rust | — | — | no mature one exists |

3. **Patents.** For MP3 they expired in 2017, the format is free, and the only problem
   is the encoder. AAC is still licensed through a patent pool, so
   it is riskier.

**What was done and what is next.** FLAC and Opus came first (stage 3, the encoders; decisions
W-A…W-H in `docs/DECISIONS.md`): `libflac-rs` for FLAC (BSD-3) and `opus-pure`, which is
already our decoder, for Opus. Both were checked in a spike: they build for wasm, and the
Opus quality matches the reference libopus. They sit behind the existing `flac` and `opus`
features, so everyone still builds only what they need. MP3 will be added when a
mature Rust encoder appears. AAC will most likely go through system encoders (Apple
AudioToolbox, Android MediaCodec, Windows Media Foundation), but Linux has no
such encoder, so "the same everywhere" will no longer hold. Until then, an app can take WAV from
frustbite and compress it with a system encoder or another package.

**Tags (stage 3, second half; decisions T-A…T-K).** frustbite writes tags without
re-encoding: into the files it saves and into existing MP3, AAC, MP4/M4A, FLAC, Ogg, WAV
and Opus CAF files. That needs no encoder at all, only the tag formats, which `lofty`
already writes; the CAF `info` chunk is our own code. Section 8.1 shows how.

---

## 2. The minimum Rust you need for this project

You do not need to write Rust from scratch. It is enough to be able to **read** the project's code and make
small changes. Below is only what actually appears in frustbite.

### 2.1. Tools

| What | Dart equivalent | Purpose |
|---|---|---|
| `rustup` | Flutter SDK installer | installs the Rust compiler and targets |
| `cargo` | `dart` / `pub` | builds, tests, dependencies |
| `Cargo.toml` | `pubspec.yaml` | describes the crate and its dependencies |
| `Cargo.lock` | `pubspec.lock` | exact dependency versions |
| crate | package | unit of code |
| crates.io | pub.dev | package repository |
| `rust-toolchain.toml` | `.fvmrc` | pins the Rust version (ours is 1.100.0) |
| `cargo clippy` | `dart analyze` | linter |
| `cargo fmt` | `dart format` | formatting |
| `cargo test` | `dart test` | tests |

Installation (once):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then open a new terminal. `rustup` installs the required Rust version and all targets
on its own from `native/rust-toolchain.toml` as soon as you run `cargo` in the
`native/` folder.

### 2.2. Our `Cargo.toml` line by line

```toml
[package]
name = "frustbite"
version = "0.2.2"
edition = "2024"

[lib]
crate-type = ["staticlib", "cdylib"]   # cdylib = dynamic library for FFI

[dependencies]
symphonia = { version = "=0.6.1", ... } # "=" means exactly this version
opus-pure = { version = "=0.2.5", optional = true }
lofty = "0.25.5"                        # without "=" it means compatible 0.25.x

[features]                              # "switches" for parts of the code
default = ["mp3", "aac", "alac", "flac", "vorbis", "opus", "wav"]
mp3 = ["symphonia/mp3"]
...
```

- **`cdylib`** is exactly the dynamic library (`libfrustbite.so` and so on)
  that Dart loads.
- **features** are conditional compilation. If you build with
  `--no-default-features --features mp3,wav`, only these two codecs
  go into the library. In Dart, this matches the setting `formats: [mp3, wav]`.
- **Why `=0.6.1`.** symphonia 0.6.1 has an mp3 duration bug, and our code
  works around it (`probe.rs`). If symphonia is updated and the bug is fixed, the workaround
  would count twice, so the version is pinned strictly.

### 2.3. Rust constructs you will see

```rust
// A function. The type goes after ":", the return type after "->".
fn add(a: u32, b: u32) -> u32 { a + b }

// Result: either Ok(value) or Err(error). Like "a value or an exception".
fn open(path: &str) -> Result<Audio, FrustbiteErrorCode> { ... }

// "?" after a call: if it is Err, return it from the current function right away.
let info = audio.info()?;

// Option: Some(x) or None. Like nullable (T?) in Dart.
let cover: Option<Cover> = ...;

// match: like switch/pattern matching in Dart 3.
match result {
    Ok(audio) => ...,
    Err(code) => code,
}

// &x is a "reference" (borrow without taking ownership). &mut x is a mutable reference.
fn info(&self) -> ...    // a method that only reads the object

// Box::new(x) puts a value on the heap. Box::into_raw hands a "raw" pointer
// out (to Dart), and Rust stops tracking it.
let ptr = Box::into_raw(Box::new(audio));
```

**Ownership.** This is the main difference between Rust and Dart. Rust has no garbage
collector. Each value has exactly one "owner", and when the owner goes away,
the memory is freed at once. That is why in FFI it matters so much **who** frees
memory. Section 3.4 covers this in detail.

**`unsafe`.** Normal Rust does not let you work with "raw" pointers. At the boundary
with Dart you cannot avoid them, and such code is marked with the word `unsafe`. This does not
mean "dangerous and bad". It means "here the programmer guarantees
correctness". All `unsafe` code in the project lives in `ffi.rs` and `wasm_alloc.rs`.

**Panic.** A panic is an emergency stop, like an unhandled exception. If
a panic "escapes" from Rust into Dart, the app crashes. That is why in `ffi.rs` every
function is wrapped in `guarded(...)`: it catches the panic with `catch_unwind` and
returns the error code `Unknown`. For this to work, the release profile sets
`panic = "unwind"` (decision R10 in `docs/DECISIONS.md`).

### 2.4. Tests in Rust

Tests live right in the module files, in a `#[cfg(test)] mod tests { ... }` block:

```rust
#[test]
fn info_wav() {
    let info = open("tone.wav").info().unwrap();
    assert_eq!(info.sample_rate, 44100);
}
```

To run them: `cd native && cargo test`. The `#[cfg(feature = "mp3")]` attribute above a test
means "compile this test only if the mp3 codec is enabled".

---

## 3. How Dart talks to Rust (FFI)

### 3.1. Why the C ABI

Dart and Rust represent strings, lists and objects differently. But both can
speak a common "language", the **C ABI**: an agreement on how to pass numbers and
pointers between functions. So Rust exposes C-style functions:

```rust
#[unsafe(no_mangle)]             // keep the function name as is
pub unsafe extern "C" fn frustbite_abi_version() -> u32 { ... }
```

- `extern "C"` means: call it by the C rules.
- `#[unsafe(no_mangle)]` means: do not "mangle" the name, so that Dart finds the function exactly
  as `frustbite_abi_version`.

**Only simple types** cross this boundary: integers, `f32`,
`bool`, pointers and structs made of these types (`#[repr(C)]`). Strings, lists and
objects are passed as "a pointer plus a length".

### 3.2. Our ABI rules

All `frustbite_*` functions follow the same rules. They are described in
`native/include/frustbite.h` and in the comments in `ffi.rs`:

1. **A function returns an error code** (`FrustbiteErrorCode`): `0` = Success,
   `1` InvalidPath, `2` UnsupportedFormat, `3` DecodingError, `4` IoError,
   `5` InvalidPointer, `6` InvalidParameter, `7` EncodingError (an encoder failed), `99` Unknown.
2. **Results are returned through out-parameters**, that is, pointers where Rust
   writes the answer. It writes them **only on Success**.
3. **An audio object is an opaque pointer** `FrustbiteAudio*` (a handle). Dart
   does not know what is inside. It only passes this handle back to the functions and
   calls `frustbite_free(handle)` at the end.
4. **Buffers allocated by Rust are also freed by Rust**, through
   `frustbite_free_f32(ptr, len)` or `frustbite_free_bytes(ptr, len)`. The length
   passed is the same one that was returned.
5. **ABI version.** `frustbite_abi_version()` returns a number (currently `4`). Dart
   compares it with its own `frustbiteAbiVersion` in `lib/src/abi.dart`. If the numbers do not
   match, the binary is not from this package version, and Dart throws a `StateError`.

All exported functions:

| Function | What it does |
|---|---|
| `frustbite_abi_version` | ABI version |
| `frustbite_open_memory(data, len, format, out)` | open audio from bytes (the bytes are copied) |
| `frustbite_open_file(path, format, out)` | open a file (not in wasm) |
| `frustbite_free(audio)` | free a handle |
| `frustbite_get_info(audio, out_info)` | fill in a `FrustbiteAudioInfo` struct |
| `frustbite_source_byte_length(audio)` | how many bytes the handle holds (for the finalizer) |
| `frustbite_decode(audio, out_samples, out_len, out_rate, out_channels)` | all the PCM |
| `frustbite_waveform(audio, buckets, mode, per_channel, out, out_len)` | waveform |
| `frustbite_free_f32(ptr, len)` | free a float buffer |
| `frustbite_get_tags_json(audio, out, out_len)` | tags as UTF-8 JSON |
| `frustbite_get_cover(audio, out, out_len, out_mime, out_mime_len)` | cover art and its MIME type |
| `frustbite_free_bytes(ptr, len)` | free a byte buffer |
| `frustbite_render(audio, sources, sources_len, ops, ops_len, out)` | apply the editing steps (JSON) and return a new handle |
| `frustbite_render_wav(audio, sources, sources_len, ops, ops_len, format, …)` | the same, but return WAV bytes |
| `frustbite_render_encoded(audio, sources, sources_len, ops, ops_len, output, output_len, …)` | the same, but return the bytes of a WAV, FLAC or Opus file; `output` is the settings as JSON |
| `frustbite_write_tags(src, src_len, request, request_len, cover, cover_len, out, out_len)` | return the bytes of a whole audio file with new tags; `request` is JSON, `cover` the image bytes |
| `frustbite_write_tags_file(src_path, dst_path, request, request_len, cover, cover_len)` | the same for a file, written atomically to `dst_path` (may equal `src_path`); not in wasm |
| `frustbite_detect_silence(audio, threshold_db, min_duration_ms, out, out_len)` | find the pauses (start/end pairs in microseconds) |
| `frustbite_free_u64(ptr, len)` | free a `u64` buffer (the result of `detect_silence`) |
| `frustbite_alloc` / `frustbite_dealloc` | wasm only: memory allocation for the web |

### 3.3. How Dart knows these functions: binding generation

You do not need to write the declarations by hand. A chain of two tools generates them:

```text
native/src/ffi.rs ──cbindgen──► native/include/frustbite.h ──ffigen──► lib/src/bindings/bindings.dart
                                 (C header)                            (Dart @Native declarations)
                                                                   └──► lib/src/enums.dart (shared enums)
```

One command runs both generation steps:

```bash
cd packages/frustbite && dart tool/generate_bindings.dart   # requires: cargo install cbindgen
```

The result is Dart code like this:

```dart
@ffi.Native<ffi.Uint32 Function()>(isLeaf: true)
external int frustbite_abi_version();
```

`@ffi.Native` says: "this function lives in the native asset of the package
`package:frustbite/src/bindings/bindings.dart`". Which file exactly
(`libfrustbite.dylib` and so on) stands behind this asset is decided by the build hook
(section 5).

> **Never edit by hand** `bindings.dart`, `enums.dart`,
> `frustbite.h`. Change the Rust code and regenerate.

`isLeaf: true` is an optimization for very short functions: the call is cheaper, but
the function must not run for long. The list of such functions is set in
`tool/generate_bindings.dart` (`_leafSymbols`). Heavy functions like `decode`
and `waveform` are not in it.

### 3.4. Memory: whoever allocates it frees it

This is the most important FFI rule. In our project it looks like this:

| What | Who allocates | Who frees | How |
|---|---|---|---|
| input bytes for `open_memory` | Dart (`calloc`/`arena`) | Dart | automatically in `ffi.using` |
| `FrustbiteAudio*` handle | Rust (`Box::into_raw`) | Rust | `frustbite_free`: explicitly in `dispose()` or by the finalizer |
| PCM/waveform buffer | Rust | Rust | `frustbite_free_f32` right after copying into Dart |
| tags JSON, cover art, MIME, retagged file bytes | Rust | Rust | `frustbite_free_bytes` right after copying |

The pattern that the Dart code always repeats the same way:

```text
1. allocate space for the out-parameters (arena)
2. call frustbite_xxx(..., &out_ptr, &out_len)
3. check the error code → on error, throw an exception
4. COPY the data from out_ptr into a Dart list (Float32List.fromList(...))
5. in finally: frustbite_free_xxx(out_ptr, out_len)
```

Why do we copy instead of "looking at" Rust memory through `asTypedList`? This way
the data has one owner, it cannot be used by accident after it is freed,
and the code works the same way on the web.

### 3.5. The finalizer: a safety net if you forget `dispose()`

`BackendAudio` (`lib/src/backend_native.dart`) registers
`NativeFinalizer(frustbite_free)`. If the garbage collector collects the object and
`dispose()` was never called, Dart calls `frustbite_free` on its own. But this is a
**safety net**, not the main path: it is better to always call `dispose()`.

`externalSize` tells the garbage collector how much native memory the object
holds. For `fromMemory` this is the size of the bytes, for `fromFile` it is 0: the file is read
from disk, and the handle does not keep it in memory.

---

## 4. One call from start to finish: `decode()`

Let us follow what happens when you write `audio.decode()`.

**Step 1. Public API** (`lib/src/frustbite_base.dart`).

```dart
AudioPcm decode() {
  _checkDisposed();          // StateError if dispose() was already called
  return _backend.decode();  // backend_native or backend_web
}
```

**Step 2. Native backend** (`lib/src/backend_native.dart`).

```dart
AudioPcm nativeDecode(int address) => ffi.using((arena) {
  final out = arena<ffi.Pointer<ffi.Float>>();   // Rust will write the pointer here
  final outLen = arena<ffi.Size>();
  final rate = arena<ffi.Uint32>();
  final channels = arena<ffi.Uint32>();
  checkError(frustbite_decode(handle, out, outLen, rate, channels));  // ← call into Rust
  final samples = _copyFloats(out.value, outLen.value);  // copy + frustbite_free_f32
  return AudioPcm(samples, rate.value, channels.value);
});
```

**Step 3. The FFI boundary** (`native/src/ffi.rs`).

```rust
pub unsafe extern "C" fn frustbite_decode(audio, out_samples, out_len, ...) -> FrustbiteErrorCode {
    guarded(|| {                                   // panic → Unknown
        if audio.is_null() || ... { return InvalidPointer; }
        match unsafe { &*audio }.decode() {        // an ordinary Rust method
            Ok(decoded) => {
                let ptr = Box::into_raw(decoded.samples.into_boxed_slice());
                unsafe { out_samples.write(ptr); out_len.write(len); ... }
                Success
            }
            Err(code) => code,
        }
    })
}
```

**Step 4. The core** (`native/src/decode.rs`). `PacketDecoder` opens the stream
again, reads the container packet by packet through **symphonia**, decodes each
packet and collects the float samples into one `Vec<f32>`. The samples are interleaved by
channel: L, R, L, R…

**Step 5. Back to Dart.** `checkError` turns the error code into an exception
(`UnsupportedFormatException` and so on, see `frustbite_exception.dart`). On
Success, `_copyFloats` copies the samples into a `Float32List` and immediately calls
`frustbite_free_f32`.

**The async variant `decodeAsync()`** does the same thing, but inside
`Isolate.run(...)`, that is, in a separate Dart thread, so that the UI does not stutter. You
cannot pass a Dart object with a finalizer to an isolate, so only the
**handle address** (`int`) is passed there. While the operation runs, the `_busy` counter prevents
calling `dispose()`: this protects against "memory freed while it is still in use".

---

## 5. Build hooks: where the app gets the library

### 5.1. What a hook is

A **build hook** is the `hook/build.dart` file in a package. Dart and Flutter
run it **automatically** on `dart run`, `dart test`, `flutter run`
and `flutter build` for each target platform. Its job is to tell
the tools: "for platform X, take this library file". The mechanism
is called *native assets* (the `hooks` and `code_assets` packages).

```text
flutter build macos
   └─ for each architecture (arm64, x86_64) runs hook/build.dart
        └─ the hook adds CodeAsset(file: .../libfrustbite.dylib)
   └─ Flutter puts the library into the app (on Apple: into a .framework)
```

### 5.2. How the library is chosen

The logic is spread across `hook/build.dart`, `lib/src/hook/resolve.dart` and
`lib/src/hook/local_build.dart`:

```text
1. user_define `library: path`  ──► take this file as is (no hash check)
2. user_define `source`:
     none      ──► add nothing (the app will crash on the first call)
     prebuilt  ──► only the prebuilt binary from the package, otherwise an error
     build     ──► only cargo build
     auto (default):
        ├─ is there prebuilt/<os>-<arch>[-sim]/<file> ? ──► check sha256 against checksums.json ──► take it
        ├─ are there Rust sources (rust/ or ../../native/) and cargo ? ──► build
        └─ otherwise ──► a clear StateError listing the options
3. `formats: [...]` ──► same as source: build (the prebuilt binary contains all codecs)
4. `local_build: true` ──► same as source: build (this is how the repository itself is set up)
```

The settings go in the **app's** `pubspec.yaml`:

```yaml
hooks:
  user_defines:
    frustbite:
      source: auto                 # or prebuilt / build / none
      # source: {default: prebuilt, linux: build}   # different per OS
      # formats: [mp3, opus]       # your own codec set (requires Rust)
      # library: path/to/libfrustbite.dylib        # your own file
```

### 5.3. What is in the published package

```text
frustbite-0.2.2 (on pub.dev)
├─ lib/ hook/ bin/ …            Dart code, the hook and setup_web
├─ prebuilt/
│  ├─ android-arm/libfrustbite.so
│  ├─ android-arm64/libfrustbite.so
│  ├─ … (12 folders in total)
│  ├─ windows-x64/frustbite.dll
│  ├─ web/frustbite.wasm        for the web; dart run frustbite:setup_web copies it
│  └─ checksums.json            {"android-arm/libfrustbite.so": "<sha256>", …}
└─ rust/                        a copy of native/ for building from source
   ├─ Cargo.toml, Cargo.lock, build.rs, src/
   ├─ rust-toolchain.toml       (trimmed: only the channel + minimal)
   └─ cargo-config.toml         (Windows +crt-static; pub drops the hidden .cargo/)
```

Important details:

- **One file name on all architectures.** On all platforms the file has
  the same name, and only the folders differ. If the names differed, Flutter would
  complain about different framework names in a universal macOS/iOS simulator build.
- **sha256 check.** If a file in the pub cache is corrupted or replaced, the build fails
  with a `checksum mismatch` error and such a file is not loaded.
- **The cargo cache** is kept separately for each Android NDK API version and each
  minimum iOS/macOS version. Cargo does not notice when they change, and without this it could
  hand you an old build.
- **Finding cargo.** The hook looks for cargo in PATH, then in `$CARGO_HOME/bin`, then in
  `~/.cargo/bin`. The last one is needed when Xcode or Android Studio is started from the Dock and does not
  see your PATH.

---

## 6. Repository map

```text
frustbite/
├─ native/                         ← Rust core (the frustbite crate)
│  ├─ Cargo.toml, Cargo.lock       dependencies, features (codecs), release profile
│  ├─ rust-toolchain.toml          Rust 1.100.0 + all target platforms
│  ├─ build.rs                     linker flags (Android 16 KB, Apple @rpath, Linux)
│  ├─ .cargo/config.toml           Windows: static C library (+crt-static)
│  ├─ cbindgen.toml                C header generation settings
│  ├─ include/frustbite.h          generated C header
│  ├─ RESEARCH.md                  why opus-pure was chosen
│  ├─ tool/third_party_licenses.py generates THIRD_PARTY_LICENSES.md
│  └─ src/                         core modules (section 7)
├─ packages/
│  ├─ frustbite/                   ← the published Dart package
│  │  ├─ hook/build.dart           build hook (section 5)
│  │  ├─ bin/setup_web.dart        dart run frustbite:setup_web (section 9)
│  │  ├─ lib/frustbite.dart        public exports
│  │  ├─ lib/src/                  implementation (section 8)
│  │  ├─ tool/                     build.dart, build_wasm.dart, generate_bindings.dart,
│  │  │                            stage_package.dart, check_pubignore.dart,
│  │  │                            memory_check.dart, generate_fixtures.sh
│  │  ├─ test/                     tests + test/fixtures/ (generated CC0 audio)
│  │  └─ example/                  CLI example
│  ├─ benchmark/                   comparison with other Dart packages
│  └─ showcase/                    Flutter demo app with an editor (section 8.2)
├─ tool/verify_native.sh           checks each binary in CI
├─ docs/                           documentation site (Blume), DECISIONS.md, ROADMAP.md
├─ .github/workflows/              ci.yaml, build_release.yaml, docs.yaml
├─ mise.toml                       short commands (optional)
├─ AGENTS.md, CONTRIBUTING.md      rules and commands
└─ pubspec.yaml                    pub workspace + local_build: true for development
```

---

## 7. The Rust core, module by module

All files are in `native/src/`.

| File | Responsibility |
|---|---|
| `lib.rs` | wires up the modules: the crate entry point |
| `error.rs` | the `FrustbiteErrorCode` enum (ABI error codes) |
| `ffi.rs` | **all** `extern "C"` functions: pointer checks, `guarded`, out-parameters |
| `source.rs` | `AudioSource`: from memory (`Arc<[u8]>`) or from a file (path); opens the stream again for each operation |
| `probe.rs` | format and codec detection, `FrustbiteAudio` (handle), `FrustbiteAudioInfo`, duration calculation, the mp3 bug workaround |
| `codecs.rs` | registry of symphonia decoders + our opus; HE-AAC detection (not supported) |
| `opus.rs` | Opus decoder based on `opus-pure`, OpusHead header parsing, pre-skip |
| `decode.rs` | `PacketDecoder`: the "packet → decoder → float samples" loop, skipping broken packets (no more than 64 in a row) |
| `waveform.rs` | streaming waveform: blocks of 256 frames → buckets (peak/rms), memory does not grow with file length |
| `tags.rs` | tags and cover art through `lofty` (CAF through `caf_tags.rs`), result as JSON |
| `edit.rs` | **editing** (stage 2): a list of `Op` operations from JSON, `render()` applies them in order to the decoded PCM; resampling through `rubato` |
| `wav.rs` | WAV writing (16-bit, 24-bit, float32) by hand, without dependencies |
| `encode.rs` | **encoding** (stage 3): parses the output settings (JSON) and passes the PCM to the right encoder; behind `frustbite_render_encoded` |
| `flac_enc.rs` | FLAC encoder on `libflac-rs`: float samples → 16 or 24-bit integers with the same rounding and clamping as `wav.rs` |
| `opus_enc.rs` | Opus encoder on `opus-pure`: resamples to 48 kHz, mono or stereo, Ogg through the `opus-pure` writer, CAF through `caf.rs` |
| `caf.rs` | Opus in CAF: writes the layout that Apple's `afconvert` writes (and that plays on iOS) and reads it back |
| `caf_view.rs` | an Opus CAF that is cut short, has an unknown `data` size (-1) or claims more frames than its packets hold is served to Symphonia's CAF demuxer as a consistent file: a new header for the packets that are really there, then the original audio bytes |
| `tag_write.rs` | **tag writing** (stage 3): parses the request JSON, writes the 11 fields and the cover with `lofty` into every tag of the file (creating the main one, and for WAV also RIFF `INFO`), sends CAF to `caf_tags.rs`; the file form copies into a temporary file, retags, syncs and renames it over the destination; behind `frustbite_write_tags` and `frustbite_write_tags_file` |
| `caf_tags.rs` | the CAF `info` chunk (`opus` feature): reads the tags of an Opus CAF and writes them, replacing the first `info` chunk or inserting one before `data` and keeping keys that are not ours |
| `silence.rs` | streaming silence search `detect_silence` (does not keep all the audio in memory) |
| `wasm_alloc.rs` | wasm only: `frustbite_alloc`/`frustbite_dealloc` |

Third-party libraries (all pure Rust, so that everything builds for wasm):

- **symphonia**: containers (mp3, mp4/m4a, ogg, mkv/webm, caf, wav, flac, adts) and
  decoders (mp3, aac, alac, flac, vorbis, pcm);
- **opus-pure**: the Opus decoder (symphonia cannot decode Opus) and the Opus encoder.
  Why it was chosen is written in `native/RESEARCH.md`;
- **libflac-rs**: the FLAC encoder (BSD-3, `flac` feature);
- **lofty**: reads and writes tags (ID3, Vorbis comments, MP4, RIFF INFO) and cover art;
- **serde_json**: gives the tags to Dart as JSON and reads the list of editing
  operations;
- **rubato**: sample rate conversion (FFT resampler, `resample`).

How the handle is built:

```rust
pub struct FrustbiteAudio {
    source: AudioSource,                 // bytes or a path
    hint: Option<FrustbiteContainer>,    // format hint
    probed: Probed,                      // result of the initial probe
    info: OnceLock<FrustbiteAudioInfo>,  // info cache (computed once)
    tags: OnceLock<...>,                 // tags cache
    ...
}
```

`OnceLock` computes a value once and is safe across threads, and this
matters because `decodeAsync` runs in another isolate. The handle is immutable,
so it can be used from different isolates at the same time.

---

## 8. The Dart package, file by file

All files are in `packages/frustbite/lib/src/`.

| File | What is inside |
|---|---|
| `frustbite_base.dart` | **the `Frustbite` class**: `fromFile`, `fromMemory`, `info`, `tags`, `cover`, `waveform`, `decode`, `edit`, `concat`, `toWav`, `saveWav`, `encode`, `saveAs`, `detectSilence`, the static `writeTags` and `writeTagsToFile`, `*Async`, `dispose`, the `_busy` counter |
| `audio_edit.dart` | `AudioEdit` (part of `frustbite_base.dart` through `part`): collects operations, encodes them as JSON and gets the result with one call to `frustbite_render` / `frustbite_render_wav` / `frustbite_render_encoded` |
| `audio_output.dart` | `AudioOutput` (`wav`, `flac`, `opusVoice`, `opusMusic`) with `FlacBitDepth`, `OpusContainer`; checks the settings and turns them into JSON for `encode` and `saveAs` |
| `silence_range.dart` | `SilenceRange`, the result of `detectSilence` |
| `backend.dart` | conditional import: `backend_native.dart` on native, `web/backend_web.dart` in the browser |
| `backend_native.dart` | `BackendAudio` on top of FFI: finalizer, ABI check, buffer copying, `Isolate.run` |
| `web/backend_web.dart`, `web/wasm_runtime.dart` | the same for the browser (section 9) |
| `bindings/bindings.dart` | **generated**: `@Native` function declarations |
| `enums.dart` | **generated**: `FrustbiteErrorCode`, `FrustbiteContainer`, `FrustbiteCodec`, `FrustbiteWaveformMode` |
| `audio_enums.dart` | public `AudioCodec`, `AudioContainer`, `WaveformMode` and their conversion to "wire" numbers |
| `audio_info.dart`, `audio_tags.dart`, `audio_pcm.dart`, `waveform.dart` | result classes; `audio_tags.dart` also has `AudioTags.copyWith` and builds and checks the JSON request of a tag write |
| `frustbite_exception.dart` | `FrustbiteException` and its subclasses, `checkError(code)` |
| `abi.dart` | `frustbiteAbiVersion = 4` and the check |
| `hook/*.dart` | build hook code (section 5) |

Usage example:

```dart
import 'package:frustbite/frustbite.dart';

Future<void> main() async {
  await Frustbite.initialize();            // required on the web; on native it only checks the ABI
  final audio = Frustbite.fromFile('song.mp3');
  try {
    print(audio.info.duration);            // duration
    print(audio.tags.title);               // title
    final wave = await audio.waveformAsync(buckets: 200);  // does not block the UI
    print(wave.data.length);
  } on UnsupportedFormatException catch (e) {
    print('Unsupported format: $e');
  } finally {
    audio.dispose();                       // free native memory
  }
}
```

### 8.1. Editing (stage 2) in one minute

```dart
final song = Frustbite.fromFile('song.mp3');
final ringtone = song
    .edit()                                   // computes nothing, only collects steps
    .trim(start: const Duration(seconds: 45), end: const Duration(seconds: 75))
    .fadeOut(const Duration(seconds: 2))
    .normalize()
    .render();                                // ONE call into Rust: decode + all steps
ringtone.saveWav('ringtone.wav');             // or toWav() → bytes
ringtone.dispose();
song.dispose();
```

What happens inside:

1. Each `AudioEdit` method adds an object like
   `{"op": "trim", "start_us": 45000000, "end_us": 75000000}` to the list and returns
   a **new** `AudioEdit` (the old one does not change).
2. `render()` turns the list into JSON bytes and calls
   `frustbite_render(audio, sources, ops_json, out)`. `sources` is an array of other
   handles for `append`/`mix` (the JSON refers to them by index).
3. Rust (`edit.rs`) decodes the whole audio into a `Vec<f32>`, applies the
   operations one by one, encodes the result as a float32 WAV (`wav.rs`) and opens it as
   a new handle. That is why all the usual methods work on the result.
4. `toWav()` calls `frustbite_render_wav`: the same thing, but instead of a handle
   it returns the WAV bytes (freed with `frustbite_free_bytes`).

Why JSON and not a separate C function for each operation: a new operation does not
change ABI signatures, and the web and native pass the same bytes. For details, see
decisions E-A…E-G in `docs/DECISIONS.md`.

**Encoding (stage 3).** `encode(output)` and `saveAs(path, output)` (and the `*Async` forms)
exist on `Frustbite` and on `AudioEdit`. `output` is an `AudioOutput`: it checks its own
settings (so a bad bitrate throws `ArgumentError` before any native call) and turns them into JSON such as
`{"format":"opus","application":"voip","channels":1,"bitrate":24000,"container":"caf","complexity":10,"vbr":true}`.
`frustbite_render_encoded` renders the PCM as `frustbite_render_wav` does, then `encode.rs`
sends it to `flac_enc.rs` or `opus_enc.rs`. The bytes are freed with `frustbite_free_bytes`.
A failing encoder gives error code 7 (`EncodingException`). Decisions W-A…W-H.

- **FLAC:** levels 0–8, 16 or 24 bit, up to 8 channels.
- **Opus:** always at 48 kHz (other rates are resampled first), 20 ms frames, mono or
  stereo. The voice preset is mono, 24 kbps, speech mode; music keeps the source's channels
  (up to 2) at 96 kbps. Mono output averages all channels; stereo from more than two
  channels fails with `UnsupportedFormat`.
- **Ogg or CAF.** CAF follows the layout of `afconvert`: `desc`, a 28-byte `kuki`, `chan`,
  `pakt`, `data`. A 24-byte `kuki` plays in `AVPlayer` only. On the iOS 26.5 simulator, FLAC
  and Opus in CAF played through `AVAudioFile`, `AVAudioPlayer` and `AVPlayer`; Opus in Ogg
  played through `AVPlayer`, but `AVAudioPlayer` rejected a stereo music file, and older iOS
  versions are undocumented. So: CAF for an iPhone without extra apps, Ogg everywhere else.
  frustbite also reads Opus in CAF, including `afconvert` files.
- **Limits:** frustbite cannot reopen an empty FLAC (0 frames; a symphonia limit, the file is
  valid); an empty source in CAF decodes to 648 frames of silence on Apple (frustbite reads
  0); everything is encoded in memory (streaming is stage 4).
- **Size:** each native library grows by about 0.4 MB. No new Cargo feature names: `flac` also
  pulls `libflac-rs`, `opus` also enables the encoder and CAF.

**Tag writing (stage 3).** `encode` and `saveAs` (and the `*Async` forms) take `tags:` and
`cover:`; the file gets exactly those, nothing is copied from the source. Existing files are
retagged with `Frustbite.writeTags(bytes, tags)` (bytes in, bytes out, also on the web) and
`Frustbite.writeTagsToFile(path, tags, to: other)` or `inPlace: true`:

```dart
final song = Frustbite.fromFile('song.mp3');
song.saveAs('song.flac', const AudioOutput.flac(), tags: song.tags, cover: song.cover);
Frustbite.writeTagsToFile('song.mp3', song.tags.copyWith(artist: 'Someone'), inPlace: true);
song.dispose(); // `song` still shows the old tags: open a new Frustbite to see the new ones
```

What happens inside:

1. `audio_tags.dart` checks the values (a string with U+0000, a year outside 1–9999, a track or
   disc outside 1–65535, a wrong cover type: `ArgumentError` before any native call) and builds
   JSON such as `{"tags":{"title":"…","year":2024,…},"cover":"keep","coverMime":null,"format":null}`.
   The cover is `"keep"`, `"set"` (the image goes in a separate buffer) or `"remove"`.
2. `frustbite_write_tags` (`tag_write.rs`) looks at the first bytes: a CAF goes to
   `caf_tags.rs`, a known signature or an ID3 tag to `lofty`, anything else is
   `UnsupportedFormat` (otherwise lofty would hunt for an MP3 frame sync and put ID3 on a WebM
   file). lofty writes the 11 fields into every tag in the file, creates the main tag when it is
   missing (for WAV both ID3v2 and RIFF INFO) and saves into a `Cursor<Vec<u8>>`. A null field is
   removed. A field whose value equals what reading reports from that tag (`tags::fields_of`) is
   left untouched with all its items (a second genre, a full date); items outside the 11 fields,
   comments with a description (`iTunSMPB`) included, stay.
3. `frustbite_write_tags_file` does the same on disk: it creates
   `.<name>.frustbite-<hex>.tmp` (mode 0600 on unix) next to the destination, copies the source
   into it, lets lofty change it in place, syncs it, gives it the source's permissions and
   renames it over the destination. On an error the temporary file is deleted and the original
   is untouched. Symlinks are resolved, a read-only destination is an `IoError`. The new file
   belongs to the user who writes it (owner and group are not kept).
4. Save time is just encode, then `frustbite_write_tags` on the result, in Dart.

- **Formats:** MP3 and AAC get ID3v2.4, MP4/M4A `ilst` and `covr`, FLAC and Ogg Vorbis comments
  with a picture, WAV ID3v2 and RIFF INFO, Opus in CAF the `info` chunk with Apple's keys
  (Apple reads it: `afinfo -i`, checked by `test/apple_tags_test.dart`). CAF has no cover.
  Matroska/WebM cannot be written (`UnsupportedFormat`).
- **Memory:** lofty moves data in 64 KB steps for MP3, AAC and FLAC, but reads MP4/M4A, WAV and
  Ogg into memory; bounded memory for them is left to stage 4.
- **ABI 4, 19 exports.** `frustbite_write_tags` exists in wasm too, `frustbite_write_tags_file`
  only on native. No new error codes, Cargo features or dependencies. Decisions T-A…T-K.

### 8.2. Showcase: the demo app with an editor

`packages/showcase/` is a Flutter app that is not published
(`publish_to: none`). You can really use it for your own files: open a
file, look at the information, tags, cover art and waveform, edit it,
listen to it and save it as WAV, FLAC or Opus. It also shows the editing API.

| File | What is inside |
|---|---|
| `lib/main.dart` | main screen: file picking (`file_picker`) or `demo.mp3`, info/tags/cover/waveform cards, the **Edit** button |
| `lib/editor_page.dart` | editor screen (see below) |
| `lib/playback.dart` | the `Playback` interface and its implementation on `audioplayers`; `SaveFile` and `saveWithFilePicker` |
| `lib/waveform_painter.dart` | `WaveformPainter`: waveform, dimming outside the selection, trim handles, red position line |
| `test/editor_test.dart` | editor widget tests with a fake `Playback` |

How the editor works:

1. **Selection.** Two handles on the source waveform (a drag gesture moves the
   nearest one) set the start and end of the trim. Their times are shown under the waveform.
2. **Operations** are applied in this order: trim → trimSilence → fadeIn and
   fadeOut (no longer than 5 s and no longer than the selection) → toMono → resample
   (8, 16, 22.05, 44.1 or 48 kHz) → normalize (−1 dB).
3. **Apply** runs `renderAsync()`, then `waveformAsync()` of the result.
   If you change any control after that, the result is marked as stale,
   and Save is unavailable until the next Apply. There is deliberately no recalculation on every
   slider move: on long files, everything would stutter.
4. **Playback** of the source and the result goes through the bytes from `toWavAsync()`,
   so Opus/Vorbis also play on iOS.
5. **Save** takes the format from a list (WAV 16-bit, 24-bit or float; FLAC; Opus voice or
   music, in Ogg or CAF), calls `encodeAsync(output, tags: source.tags, cover: source.cover)`
   (so the saved file keeps the source's tags and cover) and saves `<name>-edited.<ext>`
   (`output.fileExtension`) through `FilePicker.saveFile` (this also works on the web).
6. **Lifetime.** The editor frees its results and the player, and the source
   `Frustbite` belongs to the main screen. If the screen is closed while
   `renderAsync` is running, the result is freed in `finally`. Otherwise there would be a leak or a
   `StateError` from `dispose()` during an async operation.

What to keep in mind:

- **`audioplayers` exists only in showcase.** You must not add any players,
  or any dependencies at all, to `packages/frustbite`.
- **Tests do not touch the plugin.** `ShowcaseApp(playback:, saveFile:)` takes a
  player factory and a save function, and the tests pass fakes. In tests, wait for
  native work with `tester.runAsync`, not `pumpAndSettle`: FFI and background
  isolates run outside fake-async.
- **Runners:** only android, ios, macos and web. There are no Linux and Windows folders, so
  GStreamer is not needed anywhere.
- **macOS:** so that Save can write, both `.entitlements` files contain
  `com.apple.security.files.user-selected.read-write`.
- **Formatting:** the showcase code is written with lines of about 100 characters. Do not
  run `dart format` on `main.dart`: it expands one-line `if` statements,
  and the `curly_braces_in_flow_control_structures` lint breaks. In new code,
  always use curly braces.

---

## 9. Web: the same Rust, but in WebAssembly

The browser has no `dart:ffi` and no `.so` files, so the same Rust crate
is compiled to **`frustbite.wasm`** (the `wasm32-unknown-unknown` target):

```bash
cd packages/frustbite && dart tool/build_wasm.dart web/frustbite.wasm
```

How it works (`lib/src/web/wasm_runtime.dart`):

1. `Frustbite.initialize()` downloads `frustbite.wasm` and creates an instance
   through `WebAssembly.instantiate`, and then checks the ABI version.
2. wasm has its own separate memory, one big byte array. To pass
   data there, Dart calls `frustbite_alloc`, copies the bytes as a block, calls
   the function, reads the result from wasm memory and frees everything through
   `frustbite_dealloc` / `frustbite_free_*`.
3. On wasm32, pointers and `size_t` take 4 bytes, and `u64` takes 8. The field offsets
   of `FrustbiteAudioInfo` in the Dart code match the C struct.
4. On wasm, a Rust panic is not caught; it becomes a "trap". Dart
   turns it into an `UnknownFrustbiteException` and marks the instance as
   "poisoned". After that, all calls throw a `StateError` until you call
   `initialize()` again.

Web limitations:

- no `fromFile`, only `fromMemory`;
- `*Async` in the browser only defers the work, but still runs it on the main thread;
- the app has to serve `frustbite.wasm` next to its page: the package carries it
  (`prebuilt/web/`), and `dart run frustbite:setup_web` copies it into the
  app's `web/` (decision S-A).

---

## 10. Building for 12 platforms

### 10.1. Platforms and target triples

Each Rust platform has a "triple" string (target triple). The mapping table
is in `lib/src/hook/targets.dart`.

| Our name | Folder in `prebuilt/` | Rust triple | File |
|---|---|---|---|
| `android_armv7` | `android-arm` | `armv7-linux-androideabi` | `libfrustbite.so` |
| `android_arm64` | `android-arm64` | `aarch64-linux-android` | `libfrustbite.so` |
| `android_x86_64` | `android-x64` | `x86_64-linux-android` | `libfrustbite.so` |
| `ios_arm64` | `ios-arm64` | `aarch64-apple-ios` | `libfrustbite.dylib` |
| `ios_sim_arm64` | `ios-arm64-sim` | `aarch64-apple-ios-sim` | `libfrustbite.dylib` |
| `ios_sim_x86_64` | `ios-x64-sim` | `x86_64-apple-ios` | `libfrustbite.dylib` |
| `macos_arm64` | `macos-arm64` | `aarch64-apple-darwin` | `libfrustbite.dylib` |
| `macos_x86_64` | `macos-x64` | `x86_64-apple-darwin` | `libfrustbite.dylib` |
| `linux_aarch64` | `linux-arm64` | `aarch64-unknown-linux-gnu` | `libfrustbite.so` |
| `linux_x86_64` | `linux-x64` | `x86_64-unknown-linux-gnu` | `libfrustbite.so` |
| `windows_arm64` | `windows-arm64` | `aarch64-pc-windows-msvc` | `frustbite.dll` |
| `windows_x86_64` | `windows-x64` | `x86_64-pc-windows-msvc` | `frustbite.dll` |

### 10.2. How to build a binary by hand

```bash
cd packages/frustbite
dart tool/build.dart /tmp/out macos_arm64            # one platform
dart tool/build.dart /tmp/out macos_arm64 ios_arm64   # several
dart tool/build.dart --zigbuild /tmp/out linux_x86_64 # Linux for glibc 2.17 (requires zig)
```

The result appears in `/tmp/out/<name>/<file>`. Android needs the NDK (the
`ANDROID_NDK_ROOT` variable), iOS and macOS need Xcode.

### 10.3. What the special settings do

| Where | What | Why |
|---|---|---|
| `native/build.rs` | `-z max-page-size=16384` (Android) | Google Play requires 16 KB alignment |
| `native/build.rs` | `-install_name @rpath/libfrustbite.dylib`, `-headerpad_max_install_names` (Apple) | Flutter renames the dylib when packaging and needs room for that |
| `native/build.rs` | `-static-libgcc` (Linux) | works in minimal Docker images |
| `native/.cargo/config.toml` | `+crt-static` (Windows) | the user does not need the Visual C++ Runtime |
| CI, `cargo zigbuild …2.17` | glibc 2.17 | works on old Linux (CentOS 7 and newer) |
| `MACOSX_/IPHONEOS_DEPLOYMENT_TARGET` | macOS 13, iOS 16 | minimum OS versions |
| Android NDK API | 30 | minimum Android version |
| `--release-paths` | `--remap-path-prefix` | the binary contains no paths from your machine |

### 10.4. Checking a binary

```bash
tool/verify_native.sh /tmp/out/macos_arm64/libfrustbite.dylib macos_arm64
```

The script checks that:

- exactly 19 functions are exported, all with the `frustbite_` prefix;
- on Android, the alignment is 16 KB;
- on Linux, glibc is not newer than 2.17 and there are no extra dependencies;
- on Apple, the install name and minimum OS are correct;
- on Windows, there is no dependency on the VC++ runtime.

---

## 11. Tests and checks

```bash
# Rust (from native/)
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --release                                  # release profile, checks catch_unwind
cargo test --no-default-features --features wav       # reduced codec set

# Dart (from packages/frustbite/)
dart analyze --fatal-infos
dart test                                             # the hook builds Rust itself (local_build: true)

# Web (requires Chrome)
dart tool/build_wasm.dart test/frustbite.wasm
dart test -p chrome test/frustbite_wasm_test.dart
dart test -p chrome --compiler dart2wasm test/frustbite_wasm_test.dart

# Memory: the waveform of a one-hour file must not use more than 50 MB
dart run tool/memory_check.dart

# Showcase
cd ../showcase && flutter analyze && flutter test
```

If you have [mise](https://mise.jdx.dev), you can run the same things with shorter commands:
`mise run check`, `mise run test` and so on (see `mise.toml`).

The test audio files are in `packages/frustbite/test/fixtures/`. They
were generated by ffmpeg from synthetic tones (CC0 license) with the
`tool/generate_fixtures.sh` script. Rust tests read them from the path
`CARGO_MANIFEST_DIR/../packages/frustbite/test/fixtures/`.

**CI** (`.github/workflows/`):

- `ci.yaml`: on every push and PR to `main`: rust, dart (3 OSes), wasm,
  showcase, docs. These checks are required for merging into `main`;
- `build_release.yaml`: builds and checks the 12 platforms, stages the package and runs
  `pub publish --dry-run`. It runs on PRs that touch native code, and
  manually. On a `frustbite-v*` tag it also creates a GitHub Release;
- `docs.yaml`: the documentation site on GitHub Pages.

---

## 12. Recipes

### 12.1. Add a new function to the API

Example: an `audio.peakDb` method that returns the peak level in dB.

1. **Rust logic.** Add a method to a suitable module, for example
   `impl FrustbiteAudio { pub fn peak_db(&self) -> Result<f32, Code> {...} }`,
   and tests for it in a `#[cfg(test)]` block.
2. **FFI boundary.** Add a function to `native/src/ffi.rs` using the same pattern
   as the others:
   ```rust
   /// The doc comment goes into the header and the Dart bindings.
   #[unsafe(no_mangle)]
   pub unsafe extern "C" fn frustbite_peak_db(
       audio: *const FrustbiteAudio,
       out: *mut f32,
   ) -> FrustbiteErrorCode {
       guarded(|| {
           if audio.is_null() || out.is_null() { return FrustbiteErrorCode::InvalidPointer; }
           match unsafe { &*audio }.peak_db() {
               Ok(v) => { unsafe { out.write(v) }; FrustbiteErrorCode::Success }
               Err(code) => code,
           }
       })
   }
   ```
3. **Regenerate:** `cd packages/frustbite && dart tool/generate_bindings.dart`.
4. **Native backend:** a `peakDb()` method in `BackendAudio`
   (`backend_native.dart`) through `ffi.using` + `checkError`.
5. **Web backend:** an export in `web/wasm_runtime.dart` (`@JS('frustbite_peak_db')`)
   and a method in `web/backend_web.dart`. Both backends must have the same set
   of methods.
6. **Public API:** `double get peakDb` in `frustbite_base.dart`, with
   `_checkDisposed()`.
7. **Tests:**
   - Dart: `test/frustbite_test.dart`;
   - web: `test/frustbite_wasm_test.dart`;
   - binary check: in `tool/verify_native.sh`, increase the expected number
     of exports (`EXPECTED_EXPORTS`).
8. **ABI version.** An added function is an ABI change. Bump
   `FRUSTBITE_ABI_VERSION` in `ffi.rs` **and** `frustbiteAbiVersion` in `abi.dart`
   (together!), so that an old binary with new Dart code gives a clear
   error right away.
9. **CHANGELOG** and documentation.

### 12.2. Add or remove a codec

1. Add a feature to `native/Cargo.toml` (`[features]`) that enables the matching
   symphonia feature.
2. Add the name to `supportedFormats` in `lib/src/hook/local_build.dart`: this
   list must match the features.
3. Generate a test file (`tool/generate_fixtures.sh`) and write tests under
   `#[cfg(feature = "…")]`.
4. Update the formats table in the README and in `docs/content/05-formats-and-build.mdx`.

### 12.3. Update a Rust dependency

```bash
cd native
cargo update -p lofty          # update one crate within the version range from Cargo.toml
cargo test && cargo clippy --all-targets -- -D warnings
python3 -I tool/third_party_licenses.py   # regenerate the licenses
```

`symphonia`, `symphonia-core` and `opus-pure` are pinned on purpose, and
Dependabot does not touch them. Before updating them, read `docs/DECISIONS.md`
(R13/R14) and `native/RESEARCH.md`.

**Third-party code under MIT.** If code taken from another project gets into this project
(even if it was changed), the MIT license requires keeping the copyright notice. Here
it is done like this: the file has one line
`Contains MIT-licensed third-party code; see THIRD_PARTY_LICENSES.md.`, and
the full license text of that project is in the "Adapted code" section of the generator
`native/tool/third_party_licenses.py`. After editing the generator, regenerate
both license files: `python3 -I native/tool/third_party_licenses.py`. Do not
remove these lines: without them we would violate the license.

### 12.4. See what is really in a binary

```bash
nm -gU libfrustbite.dylib | grep frustbite_   # exported functions (macOS)
otool -L libfrustbite.dylib                   # dependencies (macOS)
lipo -info libfrustbite.dylib                 # architectures (macOS)
readelf -d libfrustbite.so                    # dependencies (Linux/Android)
```

---

## 13. Release and publishing

```text
1. Bump the version: packages/frustbite/pubspec.yaml, native/Cargo.toml (and Cargo.lock),
   add a "## X.Y.Z" section to CHANGELOG.md. Merge into main through a PR.
2. Tag the merge commit on main:
     git tag -a frustbite-vX.Y.Z -m "frustbite X.Y.Z" <commit> && git push origin frustbite-vX.Y.Z
3. CI (build_release.yaml) on the tag:
     preflight (versions match, the tag is on main)
     → build and verify the 12 platforms + wasm
     → stage: stage the package + pub publish --dry-run
     → release: GitHub Release with 15 files
4. Publishing (manual, irreversible):
     git fetch --tags && git checkout frustbite-vX.Y.Z
     cd packages/frustbite
     dart tool/stage_package.dart --from-release frustbite-vX.Y.Z --out /tmp/frustbite-publish
     cd /tmp/frustbite-publish && dart pub publish
     git checkout main
```

`stage_package.dart --from-release` checks by itself that you are exactly on this
tag, that the working folder is clean and that the version matches. Without these conditions,
sources that do not match the binaries could end up on pub.dev.

Details that are easy to trip over (checked on the 0.0.4, 0.0.5 and 0.1.0 releases):

- **What else to change when the version changes.** Besides the three files above, find
  the old version in the documentation: `^X.Y.Z` in `packages/frustbite/README.md`,
  `docs/content/index.mdx` and `docs/content/01-getting-started.mdx`, and also
  the example tag `frustbite-vX.Y.Z` in the README and `docs/content/04-webassembly.mdx`.
  A handy way to search (put in the previous version): `grep -rn "0\.1\.0" README.md docs packages native`.
  Do not touch history lines like "Editing (0.0.3)" and "stage 2 … 0.0.3" in the
  ROADMAP, or "frustbite 0.2.0 and older have no `setup_web` command" and
  "`setup_web` comes with frustbite 0.2.1" in `docs/content/04-webassembly.mdx`
  and `docs/content/01-getting-started.mdx`, "`downloadWav` and `downloadAs` come
  with frustbite 0.2.2" in `docs/content/04-webassembly.mdx`, and "since 0.2.2"
  in the README.
- **Even if Rust did not change,** still bump the version in `native/Cargo.toml`.
  The preflight in `build_release.yaml` fails if the crate and
  pubspec versions differ. To update the lock file: `cd native && cargo update -p frustbite --offline`.
- **The stage folder** must be outside the repository and empty (otherwise you get
  the `is not empty` error). It is handy to take a new one, for example
  `../frustbite-stage-X.Y.Z`, and delete it after publishing.
- **Before `pub publish`**, run `dart pub publish --dry-run` in this folder.
  It should show `0 warnings`, and the archive is about 26 MB.
- **The upload** of 26 MB takes about 30 seconds. Then pub.dev prints
  `Successfully uploaded … it may take up-to 10 minutes`. To check that the
  version is out:
  `curl -s https://pub.dev/api/packages/frustbite | python3 -c "import sys,json; print(json.load(sys.stdin)['latest']['version'])"`.
- If `gh pr merge` cannot merge the PR, CI has not passed yet: `main`
  is protected. To see the status: `gh pr checks <number>`.

If pushing the tag did not start the workflow (this happens on a network failure), start it
manually on the tag:
`gh workflow run build_release.yaml --ref frustbite-vX.Y.Z`.

---

## 14. Common problems and debugging

| Symptom | Cause | What to do |
|---|---|---|
| `Frustbite ABI mismatch` / `no usable ABI version` | the binary is not from this package version | `flutter clean`, rebuild; check `library:` |
| `checksum mismatch for prebuilt/...` | the pub cache or the file is corrupted | `dart pub cache repair` or remove the package from the cache |
| `cargo was not found on PATH or in ~/.cargo/bin` | Rust is missing, but `source: build`/`formats` needs it | install rustup or remove `formats` |
| `no prebuilt library for <target>` | a rare platform or a git dependency | install Rust (`source: build`) |
| `UnsupportedFormatException` on `.m4a` | the file is HE-AAC (not supported) | re-encode to AAC-LC or opus |
| the build in Xcode/Android Studio does not see cargo | the IDE was started without your PATH | the hook also looks in `~/.cargo/bin`; otherwise set `CARGO_HOME` |
| `StateError: Cannot dispose while an async operation is running` | `dispose()` during `*Async` | `await` the operation first |
| `StateError: Call Frustbite.initialize() …` (web) | `initialize()` was not called | `await Frustbite.initialize()` in `main()` |
| GitHub cancels macOS jobs in CI | GitHub does not have enough macOS runners | rerun: `gh run rerun <id> --failed` |

Useful tricks:

- **See what the hook decided:** run `dart --verbose run` or
  `flutter build … -v` and look for lines about `frustbite` in the output.
- **Debug Rust without Dart:** write a test in `native/src/*.rs` and run
  `cargo test test_name -- --nocapture`.
- **Clean everything that was built:** delete `native/target/` and `.dart_tool/` in
  the package; for Flutter, run `flutter clean`.

---

## 15. Glossary

- **ABI** (Application Binary Interface): an agreement on how functions call
  each other at the machine code level: argument order, type sizes.
- **C ABI**: the commonly accepted "language" that almost all languages can speak.
- **FFI**: a mechanism for calling functions from another language (`dart:ffi`).
- **crate**: a Rust package.
- **cdylib**: a dynamic library (`.so`/`.dylib`/`.dll`) built from a Rust crate.
- **feature**: a conditional compilation flag in Cargo.
- **target triple**: a platform name, for example `aarch64-apple-ios-sim`.
- **handle**: an opaque pointer to an object in Rust, which Dart only stores
  and passes back.
- **out-parameter**: a pointer through which a function returns its result.
- **build hook / native assets**: a Dart mechanism that adds native libraries
  to the app at build time.
- **prebuilt**: a binary built in advance.
- **PCM**: "raw" audio samples (numbers from −1 to 1).
- **interleaved**: channel samples alternate: L, R, L, R…
- **frame**: one sample for each channel at one moment in time.
- **waveform**: a compressed picture of loudness over time, for drawing.
- **pre-skip**: service samples at the start of Opus that must be discarded.
- **wasm**: WebAssembly, a code format for the browser.
- **trap**: an emergency stop of code in wasm (like a panic).
- **glibc**: the standard C library on Linux. Its version decides which
  distributions the binary will run on.
- **zigbuild**: building Rust for Linux with the zig compiler; it lets you pick
  an old glibc version.
- **staging**: preparing a copy of the package for publishing (`stage_package.dart`).

---

## 16. Further reading

In this repository:

- `docs/DECISIONS.md`: **why** things are done this way (all decisions R1–R27, D-A…D-L, E-A…E-H,
  W-A…W-H, T-A…T-K);
- `docs/ROADMAP.md`: what is done (reading, distribution, editing, encoding, tag writing,
  publishing) and what comes next: streaming processing, a CLI and a separate player package;
- `AGENTS.md`, `CONTRIBUTING.md`: rules and commands;
- `native/RESEARCH.md`: the choice of the opus decoder;
- `docs/superpowers/specs/` and `docs/superpowers/plans/`: the original design and plans.

External:

- [The Rust Book](https://doc.rust-lang.org/book/) (a [Russian translation](https://doc.rust-lang.ru/book/) is available): chapters 1–10 give everything you need for this project;
- [Rust by Example](https://doc.rust-lang.org/rust-by-example/): short examples;
- [dart:ffi](https://dart.dev/interop/c-interop): the official FFI documentation;
- [Hooks / native assets](https://dart.dev/tools/hooks): build hooks;
- [The Rustonomicon: FFI](https://doc.rust-lang.org/nomicon/ffi.html): FFI from the Rust side;
