# Tag Writing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** frustbite writes the 11 `AudioTags` fields and a front cover into the files it encodes and into existing files (bytes, a new file, or in place, atomically), for MP3, MP4, AAC, FLAC, Ogg, WAV and Opus in CAF, on all 12 native targets and the web.

**Architecture:** A new Rust module `tag_write.rs` turns a request JSON into lofty tag changes on a `Cursor<Vec<u8>>` (bytes form) or on a temporary copy of a file that is then renamed over the destination (file form); CAF goes through a hand-written `caf_tags.rs` that reads and writes the `info` chunk. Two new exports carry it to Dart, where `Frustbite.writeTags*` and new `tags`/`cover` arguments on `encode`/`saveAs` use them.

**Tech Stack:** Rust 1.100.0 (edition 2024), lofty 0.25.5 (already a dependency), Dart 3 (`dart:ffi`, `dart:js_interop`), Flutter for the showcase.

**Spec:** `docs/superpowers/specs/2026-11-30-tag-writing-design.md`

## Global Constraints

- No new dependencies and no new Cargo feature names. Tag writing uses the existing `lofty`; CAF tags are compiled with the `opus` feature (the only CAF frustbite reads).
- Never edit generated files (`native/include/frustbite.h`, `packages/frustbite/lib/src/bindings/bindings.dart`, `packages/frustbite/lib/src/enums.dart`): change Rust or `tool/generate_bindings.dart`, then run `dart tool/generate_bindings.dart` from `packages/frustbite/`.
- ABI version 4: `FRUSTBITE_ABI_VERSION` in `native/src/ffi.rs` and `frustbiteAbiVersion` in `packages/frustbite/lib/src/abi.dart` change together. `tool/verify_native.sh` expects 19 exports.
- Error mapping: Matroska/WebM or unknown data → `UnsupportedFormat` (2); unparsable input or a lofty panic → `DecodingError` (3); a lofty write failure on a parsed file → `EncodingError` (7); file system errors → `IoError` (4); bad request values → `InvalidParameter` (6). No new codes.
- Validation values: empty or whitespace-only string = null; a string containing U+0000 → invalid; `year` 1..=9999; `track`, `trackTotal`, `disc`, `discTotal` 1..=65535; cover data non-empty; cover MIME one of `image/jpeg`, `image/png`, `image/gif`, `image/bmp`. Dart throws `ArgumentError` before any native call; Rust returns `InvalidParameter` for the same rules.
- Retag semantics: the 11 fields are written exactly as given (null removes the field); items outside them stay. Cover: `keep` (default) / `set` (replaces the front cover, other pictures kept) / `remove` (all pictures). `cover` and `removeCover: true` together → `ArgumentError`.
- Save-time semantics: `encode`/`saveAs` with `tags`/`cover` write exactly those; null means none; nothing is copied from the source automatically.
- The decoded PCM of a file is identical before and after any tag write.
- CAF: one `info` chunk, replacing an existing one or inserted right before `data`; foreign keys kept; keys `title`, `artist`, `album`, `genre`, `comments`, `year`, `track number` (`N` or `N/T`), `album artist`, `disc number` (`N` or `N/T`); no cover (`set` and `remove` are no-ops for CAF).
- WAV files with neither tag get both ID3v2 (`id3 ` chunk, holds the cover) and RIFF `INFO`. Formats with several tags: every tag present that can hold a field gets it, and the primary tag is created when missing.
- File form: temporary file `.<file name>.frustbite-<random hex>.tmp` in the destination's folder; copy, retag, `sync_all`, rename over the destination; on error the temporary file is removed and the destination untouched. `to` equal to `path` → `ArgumentError` (Dart) / `InvalidParameter` (Rust).
- Open `Frustbite` handles are not refreshed after a write (documented, not fixed).
- `toWav`, `saveWav`, `render`, existing `encode`/`saveAs` calls without the new arguments keep their behavior.
- Commands: `source "$HOME/.cargo/env"` first. Rust from `native/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo clippy --target wasm32-unknown-unknown -- -D warnings`. Dart from `packages/frustbite/`: `dart analyze --fatal-infos`, `dart test`; web: `dart tool/build_wasm.dart test/frustbite.wasm && dart test -p chrome test/frustbite_wasm_test.dart` (also with `--compiler dart2wasm`).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A file with no tags at all (`notags.wav`, a FLAC or Opus file frustbite just encoded, an MP3 without ID3) gets tags created, not an error. (Task 2)
2. Non-ASCII text (Cyrillic, emoji, a 2 000-character comment) round-trips in every format, including CAF and an MP3 that also has an ID3v1 tag (`id3v1_cp1251.mp3`: the primary ID3v2 value is what reads back). (Task 1, Task 2)
3. Writing the same tags twice gives a file that reads the same and does not grow on the second write by more than the format's padding; retagging a retagged file works. (Task 2)
4. `inPlace` on a file that cannot be parsed (`corrupt.bin`) or whose folder is read-only fails with an error and leaves the original byte-identical and no `.frustbite-*.tmp` file behind. (Task 3)
5. Save-time tags on an empty edit (0 frames) and on Opus in CAF with a cover given produce a valid file (the CAF cover is skipped, no error). (Task 5)

---

### Task 1: CAF `info` chunk, reading and writing (Rust)

**Files:**
- Create: `native/src/caf_tags.rs`
- Modify: `native/src/lib.rs` (module, `#[cfg(feature = "opus")]`), `native/src/tags.rs` (read CAF tags), `packages/frustbite/test/fixtures/` (add `tone_apple_open.caf`: `tone_apple.caf` with its `data` size set to -1, made by a small script recorded in `tool/generate_fixtures.sh`; document it in `test/fixtures/README.md`)

**Interfaces:**
- Produces (in `caf_tags.rs`):
  - `pub(crate) struct CafTags { pub title, artist, album, album_artist, genre, comment: Option<String>, pub year, track, track_total, disc, disc_total: Option<u32> }` — or reuse a shared `TagFields` struct if Task 2's builder prefers; the field names must match `tags.rs`'s `Tags`.
  - `pub(crate) fn read_caf_tags(bytes: &[u8]) -> Option<CafTags>` (from a reader is fine too: `read_caf_tags<R: Read + Seek>(r: R)`); `None` when the file has no `info` chunk or is not CAF.
  - `pub(crate) fn write_caf_tags(bytes: &[u8], tags: &CafTags) -> Result<Vec<u8>, Code>`: returns a new CAF with one `info` chunk; not CAF / malformed chunk list → `DecodingError`.
- Consumes: `crate::error::FrustbiteErrorCode as Code`.

- [ ] **Step 1: Write the failing tests** (`#[cfg(test)]` in `caf_tags.rs`, fixtures from `packages/frustbite/test/fixtures/`):
  - `caf_tags_round_trip_on_our_caf`: encode a 1 s tone with `encode::encode` to Opus CAF (no `info` chunk), write all 11 fields (title `"Голосовое 1 🎙"`, track 3/12, disc 1/2, year 2026), read back equal; the `info` chunk sits right before `data`; decoded PCM equals the untagged file's.
  - `caf_tags_replace_keeps_foreign_keys`: on `tone_apple.caf`, write title `"x"`; the result has exactly one `info` chunk, `read_caf_tags` gives `"x"`, and the raw chunk still contains `approximate duration in seconds` and `source bit depth`.
  - `caf_tags_data_size_unknown`: on `tone_apple_open.caf` (data size -1), write tags; `data` is still the last chunk with size -1 and the file decodes to the same frame count.
  - `caf_tags_null_fields_removed`: write title+artist, then write title only; artist reads back `None`.
  - `caf_tags_track_formats`: `track number` written as `"3"` (no total) and `"3/12"`; reading accepts `"3"`, `"3/12"`, `" 3 / 12 "` and ignores `"abc"`.
  - `caf_tags_rejects_non_caf`: `tone.flac` bytes and `corrupt.bin` → `Err(DecodingError)`; truncated prefixes of `tone_apple.caf` (every length 0..len step 7) never panic.
  - In `tags.rs` tests: `tags_caf_read`: `Frustbite::open_memory` of the tagged CAF from the first test gives the 11 fields through `tag_data()` JSON; cover `None`.

- [ ] **Step 2: Run** `cargo test caf_tags` → FAIL (module missing).

- [ ] **Step 3: Implement** `caf_tags.rs` (chunk walk over `caff` header + 12-byte chunk headers, `info` = u32 BE count + NUL-terminated UTF-8 key/value pairs; keys compared case-sensitively as Apple writes them) and in `tags.rs` route `FrustbiteContainer::Caf` (or a `caff` magic) to `read_caf_tags` instead of lofty.

- [ ] **Step 4: Run** `cargo test` and both clippy commands → PASS.

- [ ] **Step 5: Commit** `feat(native): read and write CAF info tags`.

### Task 2: Tag writing in memory (Rust)

**Files:**
- Create: `native/src/tag_write.rs`
- Modify: `native/src/lib.rs`, `native/src/tags.rs` (share the field struct / lofty probing helpers if useful; reading behavior unchanged)

**Interfaces:**
- Consumes: Task 1's `read_caf_tags` / `write_caf_tags`; `FrustbiteContainer::from_hint`.
- Produces (in `tag_write.rs`):
  - `pub(crate) enum CoverAction { Keep, Set { mime: String, data: Vec<u8> }, Remove }`
  - `pub(crate) struct TagRequest { pub tags: <the 11 fields>, pub cover: CoverAction, pub format: Option<FrustbiteContainer> }`
  - `pub(crate) fn parse_request(json: &[u8], cover: &[u8]) -> Result<TagRequest, Code>`: JSON `{"tags":{"title":..,"artist":..,"album":..,"albumArtist":..,"genre":..,"comment":..,"year":..,"track":..,"trackTotal":..,"disc":..,"discTotal":..},"cover":"keep"|"set"|"remove","coverMime":string|null,"format":u32|null}`, `deny_unknown_fields`; `format` uses the same values as `frustbite_open_memory`'s hint (null = detect); `"set"` needs `coverMime` and non-empty `cover` bytes; validation per Global Constraints → `InvalidParameter`.
  - `pub(crate) fn write_tags_to_bytes(input: &[u8], request: &TagRequest) -> Result<Vec<u8>, Code>`
  - `pub(crate) fn write_tags_in_file(file: &mut std::fs::File, request: &TagRequest) -> Result<(), Code>` (changes an open read/write file in place via lofty `save_to`; for CAF reads it whole, rewrites, truncates). Task 3 uses it.

- [ ] **Step 1: Write the failing tests** (`#[cfg(test)]` in `tag_write.rs`; read back by opening the result with `FrustbiteAudio::open_memory` and comparing `tag_data()` JSON and cover):
  - `write_round_trip_every_format`: for `tone.mp3`, `tone.m4a`, `tone.aac`, `tone.flac`, `tone.ogg`, `tone.opus`, `tone.wav`, `notags.wav`, `tone_apple.caf`: write all 11 fields (Cyrillic + emoji title, 2 000-char comment, year 2026, track 3/12, disc 1/2) and a PNG cover (except CAF); everything reads back equal; the cover reads back with the same bytes and MIME (CAF: `None`).
  - `write_keeps_audio`: for each of those files, decoded samples before and after are equal.
  - `write_removes_null_fields`: write title+artist, then title only → artist `null`.
  - `cover_keep_set_remove`: on `tone.mp3` (has a cover after a `set`): `Keep` keeps the bytes; `Set` with a JPEG replaces it; `Remove` gives `None`.
  - `write_keeps_unmanaged_items`: an MP3 with an ID3v2 `USLT` lyrics frame and a FLAC with a Vorbis `REPLAYGAIN_TRACK_GAIN` comment (built in the test with lofty) keep them after a write.
  - `write_updates_secondary_tags`: `id3v1_cp1251.mp3` (ID3v1 present): after writing title `"New"`, both the ID3v2 and the ID3v1 tag (read with lofty directly) say `"New"`; frustbite reads `"New"`.
  - `wav_gets_both_tags`: `notags.wav` after a write has an ID3v2 tag and a RIFF INFO tag (lofty `TagType::Id3v2` and `TagType::RiffInfo`), both with the title.
  - `write_twice_is_stable`: writing the same request twice → equal tags; second output length ≤ first + 4 096.
  - `encoded_outputs_take_tags`: FLAC, Opus Ogg, Opus CAF and WAV produced by `encode::encode` (including a 0-frame source) accept tags and read back.
  - `unsupported_and_broken_inputs`: `tone.webm` → `UnsupportedFormat`; `corrupt.bin` → `UnsupportedFormat` or `DecodingError`; every 97-byte-step truncation of `tone.mp3`, `tone.m4a`, `tone.flac`, `tone.ogg`, `tone.wav` returns `Ok` or `Err`, never panics (lofty panics caught with `catch_unwind` → `DecodingError`).
  - `parse_request_rules`: unknown key, year 0 and 10000, track 0 and 65536, string with `\0`, `"set"` with empty bytes, MIME `image/webp` → `InvalidParameter`; `"  "` title → treated as null.

- [ ] **Step 2: Run** `cargo test tag_write` → FAIL.

- [ ] **Step 3: Implement.** lofty: probe with the hint like `tags.rs::read_tagged` (with `read_properties(false)`), for each tag in the file set/remove the managed fields (`Accessor` setters/removers, `ItemKey::AlbumArtist`, `set_track_total`, `set_disk`, `set_disk_total`, year via `ItemKey::Year` or `RecordingDate`, whichever the existing reader's `date()` reads back), create `file.primary_tag_type()` when missing (and for WAV also `RiffInfo`), apply the cover action on tags that support pictures, then `save_to` with default `WriteOptions` (ID3v2.4). Catch panics as in `tags.rs`.

- [ ] **Step 4: Run** `cargo test`, `cargo clippy --all-targets -- -D warnings`, wasm clippy → PASS.

- [ ] **Step 5: Commit** `feat(native): write tags with lofty`.

### Task 3: Tag writing to files, atomically (Rust)

**Files:**
- Modify: `native/src/tag_write.rs`

**Interfaces:**
- Consumes: `write_tags_in_file`, `TagRequest` (Task 2).
- Produces: `#[cfg(not(target_arch = "wasm32"))] pub(crate) fn write_tags_file(src: &Path, dst: &Path, request: &TagRequest) -> Result<(), Code>`. `src == dst` means in place. Missing `src` → `IoError` (`InvalidPath` only for an empty path, as `frustbite_open_file`); missing destination folder → `IoError`.

- [ ] **Step 1: Write the failing tests** (temp dirs under `std::env::temp_dir()` with a unique name, removed at the end):
  - `file_to_new_file`: `tone.mp3` copy → `dst`; `dst` reads the tags, `src` is byte-identical to before.
  - `file_in_place`: in place on a copy of `tone.flac`; reads the tags; decoded PCM unchanged.
  - `file_replaces_existing_destination`: `dst` exists with other content → replaced.
  - `file_failure_leaves_original`: in place on a copy of `corrupt.bin` and on a copy of `tone.webm` → `Err`, file byte-identical, the folder has no entry containing `.frustbite-` afterwards.
  - `file_missing_source_and_folder`: missing `src` → `IoError`; `dst` in a missing folder → `IoError`, nothing created.
  - `file_keeps_permissions` (`#[cfg(unix)]`): a 0o640 source → destination mode 0o640.
  - `file_read_only_folder` (`#[cfg(unix)]`, skipped when running as root): in place in a 0o555 folder → `IoError`, original byte-identical.

- [ ] **Step 2: Run** `cargo test file_` → FAIL.

- [ ] **Step 3: Implement**: temp name `.<dst file name>.frustbite-<16 hex from time + counter>.tmp` in `dst`'s parent; `std::fs::copy(src, tmp)`; open tmp read+write; `write_tags_in_file`; `sync_all`; `std::fs::rename(tmp, dst)`; on any error `remove_file(tmp)` and return the error.

- [ ] **Step 4: Run** `cargo test` + clippy (native and wasm) → PASS.

- [ ] **Step 5: Commit** `feat(native): write tags to files atomically`.

### Task 4: FFI exports and ABI 4

**Files:**
- Modify: `native/src/ffi.rs`, `packages/frustbite/lib/src/abi.dart`, `tool/verify_native.sh`, generated `native/include/frustbite.h` and `packages/frustbite/lib/src/bindings/bindings.dart` (regenerate)

**Interfaces:**
- Produces:
  - `frustbite_write_tags(src: *const u8, src_len: usize, request: *const u8, request_len: usize, cover: *const u8, cover_len: usize, out: *mut *mut u8, out_len: *mut usize) -> FrustbiteErrorCode` — result released with `frustbite_free_bytes`.
  - `#[cfg(not(target_arch = "wasm32"))] frustbite_write_tags_file(src_path: *const c_char, dst_path: *const c_char, request: *const u8, request_len: usize, cover: *const u8, cover_len: usize) -> FrustbiteErrorCode` — NUL-terminated UTF-8 paths, as `frustbite_open_file`.
  - `FRUSTBITE_ABI_VERSION = 4`; `EXPECTED_EXPORTS=19`.
- Consumes: `parse_request`, `write_tags_to_bytes`, `write_tags_file`.

- [ ] **Step 1: Write the failing tests** in `ffi.rs` tests: null pointers → `InvalidPointer` (`cover` may be null only with `cover_len` 0); a valid call on `tone.flac` returns bytes whose tags read back; `frustbite_write_tags_file` with the same path twice works in place; a non-UTF-8 path → `InvalidPath`; `frustbite_abi_version() == 4`.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** with `guarded`, `leak_bytes(boxed_bytes(..))`, doc comments in the style of the existing exports; bump ABI in both places; `EXPECTED_EXPORTS=19`; run `dart tool/generate_bindings.dart` from `packages/frustbite/`.
- [ ] **Step 4: Run** Rust checks, `bash tool/verify_native.sh` on a release build (as CI does), `dart analyze --fatal-infos` → PASS.
- [ ] **Step 5: Commit** `feat: tag writing exports, ABI 4`.

### Task 5: Dart API (native and web)

**Files:**
- Modify: `packages/frustbite/lib/src/audio_tags.dart` (`copyWith`, `==`, `hashCode`, private `tagsRequestJson`), `lib/src/frustbite_base.dart` (static `writeTags`, `writeTagsAsync`, `writeTagsToFile`, `writeTagsToFileAsync`; `tags`/`cover` on `encode`, `encodeAsync`, `saveAs`, `saveAsAsync`), `lib/src/audio_edit.dart` (same four terminals), `lib/src/backend.dart` (surface comment), `lib/src/backend_native.dart`, `lib/src/web/backend_web.dart`, `lib/src/web/wasm_runtime.dart`
- Test: `packages/frustbite/test/frustbite_tags_write_test.dart` (new), `test/frustbite_wasm_test.dart`

**Interfaces:**
- Consumes: Task 4 exports.
- Produces (public API, exact):
  - `AudioTags copyWith({String? title, String? artist, String? album, String? albumArtist, String? genre, String? comment, int? year, int? track, int? trackTotal, int? disc, int? discTotal})`
  - `static Uint8List Frustbite.writeTags(Uint8List bytes, AudioTags tags, {AudioCover? cover, bool removeCover = false, AudioContainer? format})`
  - `static Future<Uint8List> Frustbite.writeTagsAsync(...)` (same parameters)
  - `static void Frustbite.writeTagsToFile(String path, AudioTags tags, {String? to, bool inPlace = false, AudioCover? cover, bool removeCover = false, AudioContainer? format})`
  - `static Future<void> Frustbite.writeTagsToFileAsync(...)` (same parameters)
  - `encode(AudioOutput output, {AudioTags? tags, AudioCover? cover})`, likewise `encodeAsync`, `saveAs(path, output, {tags, cover})`, `saveAsAsync` on `Frustbite` and `AudioEdit`. When both are null, behavior and bytes are exactly as today; otherwise encode, then `writeTags` on the bytes (`format` from the output: WAV/FLAC/Ogg/CAF).
  - Backend: `static Uint8List BackendAudio.writeTags(Uint8List src, Uint8List request, Uint8List? cover)`, `static Future<Uint8List> writeTagsAsync(...)` (native: `Isolate.run`; web: `Future(() => ...)`), `static void writeTagsFile(String src, String dst, Uint8List request, Uint8List? cover)` + `writeTagsFileAsync` (web: `UnsupportedError`).

- [ ] **Step 1: Write the failing tests** in `frustbite_tags_write_test.dart`:
  - `writeTags round-trips on every writable fixture` (mp3, m4a, aac, flac, ogg, opus, wav, caf): `Frustbite.fromMemory(result).tags == written` and `cover` bytes/MIME equal (CAF: null).
  - `copyWith replaces only given fields`, `== and hashCode`.
  - `null field removes it`; `cover keep / set / removeCover`; `cover with removeCover throws ArgumentError`.
  - validation: year 0, track 65536, title with `'\u0000'`, empty cover data, MIME `image/webp` → `ArgumentError`, and no native call happens (pass a bytes argument that would fail natively).
  - `writeTagsToFile`: `to` writes a new file and the source is unchanged; `inPlace: true` changes the file; neither / both of `to` and `inPlace` → `ArgumentError`; `to == path` → `ArgumentError`; `corrupt.bin` in place → `DecodingException` or `UnsupportedFormatException`, file unchanged; `tone.webm` → `UnsupportedFormatException`; missing file → `FrustbiteIoException`.
  - `open handle keeps old tags`: open `fromFile`, read `tags`, write in place, the old handle still returns the old tags, a new handle the new ones.
  - `saveAs with tags`: for `AudioOutput.wav()`, `.flac()`, `.opusVoice()`, `.opusVoice(container: OpusContainer.caf)` with tags and a cover → reopened file has them (CAF without cover, no error); `encode` without tags is byte-identical to before this change (compare against `encode` of the same edit with no named args from a pre-computed hash in the test or simply `encode(o) == encode(o, tags: null)`).
  - `empty edit with tags`: `edit().trim(end: Duration.zero).encode(AudioOutput.flac(), tags: ...)` reopens with the tags and 0 frames.
  - async forms of all four.
  - In `frustbite_wasm_test.dart`: `writeTags` and `writeTagsAsync` round-trip on `tone.flac` and our Opus CAF; `writeTagsToFile` throws `UnsupportedError`; `encode(.., tags:)` works.

- [ ] **Step 2: Run** `dart test test/frustbite_tags_write_test.dart` → FAIL.

- [ ] **Step 3: Implement**; dartdoc on every new member, including the open-handle note on `writeTagsToFile`, the CAF-has-no-cover note, and the memory note (MP4/WAV/Ogg are read into memory by the file form). Rebuild the wasm (`dart tool/build_wasm.dart test/frustbite.wasm`).

- [ ] **Step 4: Run** `dart analyze --fatal-infos`, `dart test`, and both Chrome runs → PASS.

- [ ] **Step 5: Commit** `feat: writeTags and tags on encode/saveAs`.

### Task 6: Apple check and showcase

**Files:**
- Modify: `packages/frustbite/test/apple_decode_test.dart` (or a new `apple_tags_test.dart` with `@TestOn('mac-os')`), the showcase editor (`editor_page.dart`) save path

- [ ] **Step 1:** Test `Apple reads CAF and FLAC tags`: write a CAF (Opus voice) and a FLAC with title `"Голосовое 1"` and artist `"frustbite"`; `afinfo -i <file>` prints an `info dictionary:` block whose `title` line contains `"Голосовое 1"` and `artist` line `"frustbite"` (checked by hand on macOS: `afinfo -i` shows the CAF `info` chunk and FLAC Vorbis comments).
- [ ] **Step 2:** Showcase: saving passes `tags: source.tags, cover: source.cover`; the existing showcase test checks the saved file's tags equal the source's.
- [ ] **Step 3: Run** `dart test test/apple_*` (macOS) and the showcase tests (`flutter test` in the showcase package) → PASS.
- [ ] **Step 4: Commit** `test: Apple reads written tags; showcase keeps tags`.

### Task 7: Docs, roadmap, decisions, changelog

**Files:**
- Modify: `README.md`, `packages/frustbite/README.md` (section "Tags": reading, writing at save time, retagging, in place, formats table with what each stores, CAF without cover, memory note, reopen note), `docs/content/*` (editing/encoding page and API reference page that lists methods), `docs/DECISIONS.md` (stage 3 rulings T-A onward: entry points and semantics, cover tri-state, CAF info chunk with the Apple spike, WAV both tags, file form atomicity, memory limits of lofty, handles not refreshed, ABI 4 / 19 exports), `docs/ROADMAP.md` (stage 3 done in 0.2.0; remove stale items: stage 5 done, first CI run done, PRs #2 and #4 closed), `docs/DEVELOPER_GUIDE.md` and `docs/DEVELOPER_GUIDE.ru.md` (rows for `tag_write.rs`, `caf_tags.rs`, the new exports), `AGENTS.md` (ABI 4, 19 exports, modules), `packages/frustbite/CHANGELOG.md` (`## 0.2.0 (unreleased)` with Added / Changed lines).

- [ ] **Step 1:** Write the docs; every Dart snippet in the READMEs compiles (copy into a scratch test and `dart analyze`).
- [ ] **Step 2:** `npm run build` in `docs/` (the docs site) → no errors; `dart doc --dry-run` (or `dart doc` to a temp dir) in `packages/frustbite/` → 0 warnings.
- [ ] **Step 3: Commit** `docs: tag writing`.
