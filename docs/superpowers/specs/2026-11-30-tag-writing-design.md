# Tag writing design

Date: 2026-11-30. Size: a project (stage 3, second half). Target version: 0.2.0.

## Intent

frustbite reads tags and cover art, and since 0.1.0 it writes FLAC and Opus, but every file it
writes is anonymous: a voice message saved as Opus has no title, and a song converted from MP3
to FLAC loses its artist, album and cover. Apps also have no way to fix the tags of a file the
user already has. This stage lets an app **put tags into the files frustbite writes** and
**change the tags of existing files**, the same way on all 12 native targets and on the web,
without ever damaging the user's original file.

The author delegated every technical choice ("ты сам решай, делай как лучше"). Everything below
that is not in the roadmap is my call.

## Goals

- **Tags at save time.** `encode`, `encodeAsync`, `saveAs` and `saveAsAsync` (on `Frustbite`
  and `AudioEdit`) take optional `tags` and `cover`. Works for every `AudioOutput`: WAV, FLAC,
  Opus in Ogg, Opus in CAF.
- **Changing tags of an existing file**, in memory (works on the web) and on disk:
  - `Frustbite.writeTags(bytes, tags, ...)` returns new bytes;
  - `Frustbite.writeTagsToFile(path, tags, to: other)` writes a **new** file (the roadmap's
    default);
  - `Frustbite.writeTagsToFile(path, tags, inPlace: true)` changes the file itself, through a
    temporary file that atomically replaces the original, so a failure never leaves a broken
    or half-written file.
  - Async forms of both.
- **Formats written:** MP3, MP4/M4A, AAC (ADTS), FLAC, Ogg (Opus and Vorbis), WAV, and **Opus
  in CAF** (iPhone). Everything frustbite reads except Matroska/WebM.
- **The audio is never touched**: only metadata changes, the decoded PCM before and after is
  identical.
- **Round trip**: what is written reads back through `Frustbite.tags` / `cover` unchanged, CAF
  included (reading CAF tags is new).
- Apple reads the CAF tags (checked in a spike, below), and other players read the rest
  (standard tag formats through `lofty`).

## Non-goals

- Fields beyond the 11 of `AudioTags` (lyrics, ReplayGain, composer, custom keys) as **input**.
  Such items already in a file are kept untouched when it is retagged.
- Managing several pictures (back cover, booklet). Only the front cover is set or removed.
- Tags in Matroska/WebM (lofty cannot write them): `UnsupportedFormatException`.
- Choosing the ID3 version or tag flavour per format: one sensible choice per format (below).
- Bounded memory for every format. `lofty` 0.25.5 moves data in 64 KB steps for ID3v2 in
  MP3/AAC and for FLAC, but reads the file (or everything after the tags) into memory for
  MP4/M4A, WAV and Ogg. Own streaming writers for those (moving `moov` and fixing chunk
  offsets, re-paging Ogg) would be the largest part of the work; they belong with streaming in
  stage 4. The docs say so. My call.
- Cover art in CAF: the format has no standard place for it (see rules).

## Anti-goals

- Damaging the user's file: a crash, a power cut or an error during `inPlace` must leave the
  original intact. A failed `to:` must not leave a half-written destination.
- Changing the audio, or losing tag items the app did not ask to change.
- A panic or crash on a hostile file: it is an error, never a crash (as with reading).

## Approaches

1. **Tags only at save time** (`encode` / `saveAs` with `tags:`). Smallest, but apps cannot
   fix the tags of files users already have, which is half of the roadmap item.
2. **Save time plus retagging existing files, with file work in Rust** (chosen). The file form
   copies the file and lets `lofty` change the copy in place (MP3, AAC and FLAC without
   reading the file into memory; see non-goals for the rest); `inPlace` writes a temporary file
   next to the original and renames it over. The bytes form covers the web.
3. **The same, but Dart reads the whole file into memory** and calls the bytes form. Simpler,
   but every format then costs the file size in memory twice (Dart and Rust); rejected.

Chosen: 2 (my call; the author delegated it).

## Spike (done)

- An Opus CAF from `afconvert` (`tone_apple.caf`) with its `info` chunk replaced by one with
  `title`, `artist`, `album`, `year`, `track number`, `genre`, `comments` (Cyrillic included):
  `AudioFileGetProperty(kAudioFilePropertyInfoDictionary)` and `AVURLAsset.loadMetadata` return
  every key. A **second** `info` chunk is ignored: Apple reads only the first one, so frustbite
  replaces the existing chunk rather than adding one.
- `lofty` 0.25.5 (already a dependency) writes MP3, MP4, AAC, FLAC, Ogg Opus/Vorbis and WAV,
  to a `File` or to a `Cursor<Vec<u8>>`.

## Dart API

```dart
// Save time (also on AudioEdit, and the async forms):
Uint8List encode(AudioOutput output, {AudioTags? tags, AudioCover? cover});
void saveAs(String path, AudioOutput output, {AudioTags? tags, AudioCover? cover});

// Existing files:
static Uint8List writeTags(Uint8List bytes, AudioTags tags,
    {AudioCover? cover, bool removeCover = false, AudioContainer? format});
static void writeTagsToFile(String path, AudioTags tags,
    {String? to, bool inPlace = false, AudioCover? cover, bool removeCover = false,
     AudioContainer? format});
static Future<Uint8List> writeTagsAsync(...);       // same parameters
static Future<void> writeTagsToFileAsync(...);      // same parameters
```

```dart
final song = Frustbite.fromFile('song.mp3');
// Convert and keep the tags:
song.saveAs('song.flac', const AudioOutput.flac(), tags: song.tags, cover: song.cover);
// Fix the artist of an existing file, into a new file:
Frustbite.writeTagsToFile('song.mp3', song.tags.copyWith(artist: 'Someone'),
    to: 'song-fixed.mp3');
```

Rules:

- **At save time** the new file gets exactly the given tags and cover; null means none. Tags
  are not copied from the source automatically: the pipeline stays explicit (an edit may join
  several sources), and copying is one argument (`tags: song.tags, cover: song.cover`).
- **Retagging**: the 11 fields of `AudioTags` are written exactly as given, so a null field is
  **removed** from the file. The usual pattern is read, `copyWith`, write. Items outside the
  11 fields stay as they are.
- **Cover when retagging**: `cover` replaces the front cover; `removeCover: true` removes all
  pictures; neither keeps the pictures as they are; both is an `ArgumentError`. (A cover is
  large binary data; keeping it by default avoids making every caller pass it back.)
- `writeTagsToFile` needs exactly one of `to` and `inPlace: true`; `to` equal to `path` (same
  normalised path) is an `ArgumentError` pointing to `inPlace`. An existing file at `to` is
  replaced, as `saveAs` does.
- `format` is the same optional hint `fromMemory` / `fromFile` take; normally detection is
  automatic.
- Web: `writeTags` and `writeTagsAsync` work; `writeTagsToFile*` throw `UnsupportedError`, as
  `saveAs` does.
- **Open handles are not refreshed.** A `Frustbite` caches its tags, cover and info when first
  read. After `writeTagsToFile` (in place or over another open file), an existing handle still
  returns the old tags; open a new one to see the new tags. The audio itself is unchanged, so
  decoding stays correct. Documented on `writeTagsToFile`. My call (a registry of open handles
  would buy little).
- `AudioTags` gains `copyWith` (non-null arguments replace; clearing a field means building a
  new `AudioTags`), `==` and `hashCode`.

### Validation (`ArgumentError`, before any native call)

- Strings: an empty or whitespace-only string counts as null (the reader already treats it so);
  a string containing U+0000 is rejected (it breaks RIFF INFO and CAF).
- `year`: 1 to 9999. `track`, `trackTotal`, `disc`, `discTotal`: 1 to 65535 (the MP4 limit).
- `cover.data` must not be empty; `cover.mimeType` must be `image/jpeg`, `image/png`,
  `image/gif` or `image/bmp` (what the reader reports).

### Errors

- Container that cannot hold tags here (Matroska/WebM) or unknown data:
  `UnsupportedFormatException`.
- The input cannot be parsed (truncated, hostile, or lofty panics): `DecodingException`. A
  lofty panic is caught as in reading.
- Writing fails (lofty write error on a valid file): `EncodingException`.
- File system errors (source missing, destination folder missing, rename fails):
  `FrustbiteIoException`.

## Per-format behaviour

| Format | Tag written | Cover |
|--------|-------------|-------|
| MP3 | ID3v2.4 (lofty default) | APIC front cover |
| AAC (ADTS) | ID3v2.4 at the start | APIC |
| MP4 / M4A | `ilst` atoms | `covr` |
| FLAC | Vorbis comments | `PICTURE` block |
| Ogg Opus / Vorbis | Vorbis comments | `METADATA_BLOCK_PICTURE` |
| WAV | ID3v2.4 `id3 ` chunk **and** RIFF `INFO` | in ID3v2 only |
| Opus in CAF | CAF `info` chunk (own code) | not stored |

- **Several tags in one file** (for example ID3v1 + ID3v2 + APE in an MP3): the managed fields
  are written to every tag already present that can hold them, and the format's primary tag
  is created when missing, so no stale old value survives in a secondary tag. WAV files with
  neither tag get both (players differ in which they read).
- **CAF**: the `info` chunk maps `title`, `artist`, `album`, `genre`, `comments`, `year`, and
  `track number` (`N` or `N/T`) to Apple's standard keys, plus `album artist` and
  `disc number` (`N` or `N/T`) as extra keys (Apple returns any key; frustbite reads them
  back). Existing keys that are not ours (`approximate duration in seconds`,
  `source bit depth`, ...) are kept. The chunk replaces an existing `info` chunk or is inserted
  before `data`, so a `data` chunk of unknown size (-1) stays last. The cover is skipped: CAF
  has no standard picture chunk. `removeCover` on CAF is a no-op.
- **Reading CAF tags** (new): `tags.rs` reads the `info` chunk itself for `Caf`, with the same
  key mapping; `cover` stays null.

## Native side

- New module `native/src/tag_write.rs`: builds the lofty tags from the JSON, writes them to a
  `Cursor<Vec<u8>>` (bytes form) or to a `File` (file form), handles the cover action, and
  calls `caf_tags.rs` for CAF. The CAF `info` reading and writing live in
  `native/src/caf_tags.rs`.
- Two exports, JSON like the edit and output settings (E-A, W-A):
  - `frustbite_write_tags(src, src_len, request_json, request_json_len, cover, cover_len,
    out, out_len)`;
  - `frustbite_write_tags_file(src_path, dst_path, request_json, request_json_len, cover,
    cover_len)`, native only (absent from the wasm build).
  - The request JSON: `{"tags": {...the 11 fields...}, "cover": "keep"|"set"|"remove",
    "coverMime": "...", "format": <container hint or null>}`; unknown fields rejected.
- **File form**: the destination is first written as a temporary file in the destination's
  folder (`.<name>.frustbite-<random>.tmp`): copy the source, change its tags with lofty in
  place, flush and sync, then rename over the destination. `inPlace` is the same with the
  destination equal to the source. On any error the temporary file is removed and the
  destination is untouched. The copy keeps the source's permissions (`std::fs::copy`).
  Rename is atomic on the same file system on Linux, macOS, Android and iOS; on Windows
  `std::fs::rename` replaces the file with `MoveFileExW(REPLACE_EXISTING)`.
- **Save time** is composed in Dart: encode, then `writeTags` on the bytes (one extra copy of
  the output, small for FLAC and Opus). `render_encoded` stays unchanged.
- ABI version 4; `tool/verify_native.sh` expects 19 exports. No new Cargo features: tag
  writing comes with the existing `lofty` dependency; CAF tags with the `opus` feature.

## Testing

- **Rust**: for every writable format, write the 11 fields and a cover, read back with the
  existing reader, compare; retag keeps decoded PCM identical; retag keeps an unmanaged item
  (an ID3 lyrics frame, a Vorbis custom comment); null fields are removed; cover keep / set /
  remove; secondary tags updated (an MP3 with ID3v1 + ID3v2); WAV gets both tags; CAF insert
  (our CAF, which has no `info` chunk, and a fixture whose `data` size is -1) and replace (`tone_apple.caf`, keeps Apple's keys); Matroska gives
  `UnsupportedFormat`; truncated and fuzzed inputs give an error, never a panic.
- **File form**: `to` writes a new file and leaves the source byte-identical; `inPlace`
  changes the file; a failure (unparsable input) leaves the original byte-identical and no
  temporary file behind; a missing destination folder is `IoError`.
- **Dart**: API rules and validation, async forms, web tests for `writeTags` (Chrome, wasm).
- **Apple** (`@TestOn('mac-os')`): a CAF and a FLAC written with tags read back through
  `afinfo` / the info dictionary.
- **Showcase**: saving keeps the source's tags and cover in the saved file.

## Docs

README (repo and pub.dev) section "Tags", docs site editing/encoding pages, DECISIONS T-A and
onward, ROADMAP (stage 3 done; also drop the stale items: stage 5 done, first CI run done,
PRs #2 and #4 closed), developer guide (EN and RU) rows for the new modules, AGENTS.md,
CHANGELOG `## 0.2.0`.

## Left to the builder

- The lofty calls for each format and the conversion of the 11 fields (`Accessor`,
  `ItemKey`), within the rules above.
- The exact FFI signature details, Dart backend plumbing and isolate use, following the
  existing export and async patterns.
- Test fixture creation (small files with ID3v1+ID3v2, lyrics, Vorbis custom comments).
