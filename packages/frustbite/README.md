# frustbite

[![CI](https://github.com/sb-dor/frustbite/actions/workflows/ci.yaml/badge.svg?branch=main)](https://github.com/sb-dor/frustbite/actions/workflows/ci.yaml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/sb-dor/frustbite/blob/main/LICENSE)
[![Docs](https://img.shields.io/badge/docs-sb--dor.github.io%2Ffrustbite-informational)](https://sb-dor.github.io/frustbite/)
[![pub package](https://img.shields.io/pub/v/frustbite.svg)](https://pub.dev/packages/frustbite)

<img src="https://raw.githubusercontent.com/sb-dor/frustbite/main/packages/frustbite/doc/showcase.webp" alt="frustbite: the showcase app on iPhone in light and dark mode, with stream info, tags, cover art and a waveform, next to an editing example" width="100%">

Read and edit audio in Dart and Flutter: stream info, tags, cover art, waveforms and
decoded PCM; trim, join, mix, fade, normalize, resample and save as WAV, FLAC
or Opus; write tags and cover art. A Rust crate does the work through FFI and
Dart build hooks on native platforms and through WebAssembly on the web.

Full documentation: <https://sb-dor.github.io/frustbite/>.

New to audio, Rust or FFI? The [developer guide](https://github.com/sb-dor/frustbite/blob/main/docs/DEVELOPER_GUIDE.md)
([на русском](https://github.com/sb-dor/frustbite/blob/main/docs/DEVELOPER_GUIDE.ru.md)) explains how frustbite works inside, step by step: the
Rust core, how Dart calls it, the build hook, the web build, tests and
releases.

## Why frustbite

Playing audio in Flutter is easy, but doing anything else with it is not:
reading its length and tags, drawing its waveform, cutting it or converting it.
The usual answer has been FFmpeg, and FFmpegKit, the common FFmpeg wrapper for
Flutter, was retired in 2025 (community forks carry on). FFmpeg adds tens of
megabytes to an app, does not run on the web, and is licensed under the LGPL or
GPL. The other option is a separate plugin for each task, often for Android
and iOS only.

frustbite does these jobs in one package:

- one Dart API on Android, iOS, macOS, Windows, Linux and the web;
- a native library of about 2 to 4 MB per platform;
- MIT license, and no dependencies on other Dart packages;
- plain Dart, so it also runs on a server or in a command line tool, not only
  in Flutter.

What people use it for:

| Task | What frustbite gives you |
| --- | --- |
| Voice messages in a chat app | the waveform bars and the duration |
| A podcast or music app | tags, cover art and duration without playing the file; a waveform for the seek bar |
| A music library or tag editor | fix the title, artist or cover of an MP3, M4A, FLAC, Ogg or WAV file, without re-encoding |
| Speech recognition (Whisper and similar) | the 16 kHz mono WAV these models expect: `edit().toMono().resample(16000).toWav()` |
| Trimming before upload (social apps, ringtones) | trim, fades and normalization on the device |
| An audio editor | joins with crossfades, mixing, silence removal |
| Opus or Vorbis on iOS | convert to WAV and hand it to any player; iOS does not play them from Ogg or WebM |
| Processing on a server | the same code in a Dart backend |

## What frustbite does not do

frustbite reads and edits audio and writes tags. It does not:

- **Play audio.** It has no player and no audio output. Use a player package
  such as [`audioplayers`](https://pub.dev/packages/audioplayers),
  [`just_audio`](https://pub.dev/packages/just_audio) or
  [`media_kit`](https://pub.dev/packages/media_kit) and hand it the WAV bytes
  from `toWav()`. Converting first also lets a player play formats its
  platform cannot decode, such as Opus or Vorbis on iOS.
- **Record.** It has no microphone input. Record with another package, then
  open the file or bytes with frustbite.
- **Write MP3 or AAC.** Output is WAV, FLAC or Opus; for why there is no MP3
  or AAC output, see
  [Output formats](#output-formats-wav-flac-opus-mp3-and-aac). Tags of
  existing MP3 and AAC files can be changed (see [Tags](#tags)).
- **Open URLs.** It takes a file path or bytes, so download the file first.

Playing an edit with `audioplayers`:

```dart
import 'package:audioplayers/audioplayers.dart';
import 'package:frustbite/frustbite.dart';

Future<void> preview(Frustbite song, AudioPlayer player) async {
  final wav = await song
      .edit()
      .trim(end: const Duration(seconds: 30))
      .fadeOut(const Duration(seconds: 2))
      .toWavAsync();
  await player.play(BytesSource(wav, mimeType: 'audio/wav'));
}
```

## Output formats: WAV, FLAC, Opus, MP3 and AAC

frustbite reads all of these formats (see [Formats](#formats)). This section is
about **saving**: WAV, FLAC and Opus are written; MP3 and AAC are not. How to
save is in [Encoding](#encoding).

| Format | Compression | One minute of stereo | Quality | Plays everywhere? |
| --- | --- | --- | --- | --- |
| **WAV** | none | about 10 MB | the original | yes |
| **FLAC** | lossless | about 5 to 6 MB | the original | almost everywhere |
| **MP3** | lossy | about 1 MB at 128 kbps | good | yes |
| **AAC** | lossy | about 1 MB | better than MP3 | yes |
| **Opus** | lossy | about 0.2 to 0.7 MB | the best per kilobyte | Android, browsers, most apps; on Apple, in a CAF file |

- **WAV** is sound with no compression: a 44-byte header that says, for
  example, "stereo, 44100 Hz, 16-bit", then the samples one after another.
  Almost every device, browser and player plays a 16-bit WAV. That is what
  `toWav()` and `saveWav()` write by default (`WavFormat.pcm16`); the 24-bit
  and float formats are for studio work, and some simple players cannot play
  them.
- **FLAC** is "WAV in a zip file": lossless, about half the size, and it
  unpacks to exactly the same samples. It is used for high-quality music and
  archives.
- **Opus** is a modern lossy format designed for the internet, used for voice
  messages in WhatsApp and Telegram, calls in Discord and WebRTC, and audio on
  YouTube. Speech stays clear at 16 to 24 kbps. Apple platforms play it from
  a CAF file; see [Encoding](#encoding).

Converting an MP3 to WAV is one line, `Frustbite.fromFile('song.mp3').saveWav('song.wav')`,
and works the same for every format frustbite reads. It does not bring back
what the MP3 lost; it keeps the sound exactly as it is, in a file about ten
times bigger. So WAV is best as a step in between: to hand to a player, to feed
to a speech model, or to keep the result of an edit without losing more.

### Why WAV first

WAV needs no encoder, so it came first. frustbite writes it by hand in about 130 lines of Rust,
with no dependency. It loses nothing, so an edit can be saved and edited again
any number of times without getting worse. And `render()` gives back a normal
`Frustbite` held as a float WAV in memory, so every method works on the result.

### Why no MP3 or AAC output

Reading a format needs a decoder; saving it needs an encoder, and a good one
is a big piece of work: it models what the ear cannot hear and throws that
away. LAME, the standard MP3 encoder, took more than 20 years to mature. The
existing encoders do not fit frustbite's rules: the core is pure Rust, so it
builds for 12 native targets and for WebAssembly, and its dependencies are
MIT, Apache-2.0, BSD, Zlib or MPL-2.0, so any app can use it without licensing
trouble.

- **MP3.** The patents expired in 2017, so the format is free to use. The
  encoders are the problem: LAME is C under the LGPL, and the Rust MP3
  encoders are either LGPL too (`shine-rs`) or too new to judge.
- **AAC.** There is no mature pure-Rust AAC encoder; the good ones are C
  (`fdk-aac` under its own non-free license, `libxaac`). AAC is also still
  licensed through a patent pool.

FLAC and Opus came first, since encoders with fitting licenses exist for both.
MP3 can follow once a good pure-Rust encoder does. AAC is
further off, most likely through the encoders the operating systems ship
(Apple, Android and Windows have one; Linux does not). Until then, an app can
take the WAV from frustbite and compress it with a platform encoder or another
package.

## Showcase

The [Flutter showcase](https://github.com/sb-dor/frustbite/tree/main/packages/showcase),
pictured at the top, opens an audio file or a bundled sample and shows its
stream info, tags, cover art and waveform. Its editor trims, fades, normalizes,
resamples and converts to mono, plays the source and the result, and saves the
result as WAV, FLAC or Opus with the source's tags and cover. The showcase
plays audio with `audioplayers`; frustbite itself has no dependency on it.

## Install

```yaml
dependencies:
  frustbite: ^0.2.2
```

The package carries the prebuilt native library for every native target (12
in all) in its `prebuilt/` directory, and the build hook picks the one for your
target. The build is offline and hermetic: nothing is downloaded, no Rust
toolchain is needed, and the hook verifies each library against the SHA-256 in
`prebuilt/checksums.json` before it is used. Supported platforms: Android, iOS,
Linux (glibc-based distributions with glibc ≥ 2.17; not musl), macOS, Windows
and the web. The web needs one extra command, `dart run frustbite:setup_web`
(see [Web](#web)).

## Platform requirements

The prebuilt binaries target these minimum OS versions:

| Platform | Minimum |
| --- | --- |
| iOS | 16.0 |
| macOS | 13.0 |
| Android | API 30 (Android 11) |
| Linux | glibc-based distributions with glibc ≥ 2.17 (CentOS 7 and newer); musl distributions such as Alpine are not supported |

A Flutter app has to raise its own minimums to match, or the build fails or the
app does not load the library:

- **iOS**: in `ios/Podfile` set `platform :ios, '16.0'`, and set the iOS
  Deployment Target of the Runner target to 16.0 in Xcode.
- **macOS**: in `macos/Podfile` set `platform :osx, '13.0'`, and set
  `MACOSX_DEPLOYMENT_TARGET = 13.0` (Xcode: macOS Deployment Target).
- **Android**: in `android/app/build.gradle(.kts)` set `minSdk = 30`
  (`minSdkVersion 30` in older Groovy files).

Windows binaries link the C runtime statically, so no Visual C++
Redistributable is needed. For other minimums, build from source (see
[Build options](#build-options)).

### iOS privacy manifest

Apple requires an app to declare the "required reason" APIs that its code, and
the libraries in it, call. The iOS libraries import `stat` and `fstat` (from the
Rust standard library, to open a file and read its size), which Apple lists
under the **file timestamp** category. The library never reads or exposes a
timestamp, but Apple matches on the API, not on how it is used. No other
required-reason API is imported: not `getattrlist`, `mach_absolute_time` or the
disk space calls (`statfs`, `statvfs`). A pure Dart package cannot ship a
`PrivacyInfo.xcprivacy` of its own, so the app declares the reason in its
`ios/Runner/PrivacyInfo.xcprivacy`. Put this fragment inside the top-level
`<dict>` of that file:

```xml
<key>NSPrivacyAccessedAPITypes</key>
<array>
  <dict>
    <key>NSPrivacyAccessedAPIType</key>
    <string>NSPrivacyAccessedAPICategoryFileTimestamp</string>
    <key>NSPrivacyAccessedAPITypeReasons</key>
    <array>
      <!-- files inside the app container (bundled or downloaded assets) -->
      <string>C617.1</string>
      <!-- files the user picked, for example with a document picker -->
      <string>3B52.1</string>
    </array>
  </dict>
</array>
```

Declare only the reasons that match what your app does: `C617.1` if it opens
audio files in its own container, `3B52.1` if it opens files the user granted
access to. Third-party-SDK reason `0A2A.1` is for SDK code and does not fit an
app that calls Frustbite. macOS needs no manifest.

## Quick start

```dart
import 'package:frustbite/frustbite.dart';

void main() {
  final audio = Frustbite.fromFile('song.mp3');
  try {
    final info = audio.info;
    print('${info.codec.name}, ${info.sampleRate} Hz, ${info.duration}');
    print('${audio.tags.artist} - ${audio.tags.title}');

    final waveform = audio.waveform(buckets: 200);
    print(waveform.channel(0).length); // 200 amplitudes in [0, 1]

    final pcm = audio.decode(); // interleaved Float32List
    print(pcm.frames);
  } finally {
    audio.dispose();
  }
}
```

A runnable version lives in [`example/frustbite_example.dart`](example/frustbite_example.dart):

```sh
dart run example/frustbite_example.dart song.mp3
```

Use `Frustbite.fromMemory(bytes)` on every platform, including the web. The
container is detected from the content; the optional `format:` argument is only
an advisory hint, and a wrong hint is not an error.

## Formats

| Codec | Containers |
| --- | --- |
| MP3 | MP3 |
| AAC-LC | MP4/M4A, ADTS |
| ALAC | MP4/M4A |
| FLAC | FLAC |
| Vorbis | Ogg |
| Opus | Ogg, WebM/Matroska, CAF |
| PCM | WAV |

Known limitations:

- **HE-AAC** (HE-AAC and HE-AACv2) is unsupported. It throws
  `UnsupportedFormatException` when SBR is signalled explicitly. Implicit-SBR
  and ADTS HE-AAC cannot be detected when the file is opened and may decode as
  the AAC-LC core.
- **Opus in MP4** is unsupported. Opus in Ogg, in WebM/Matroska and in CAF
  (including files from Apple's `afconvert`) is supported.
- **An empty FLAC** (no samples) cannot be opened again. frustbite writes a
  valid file; the decoder it reads with rejects it.
- **An empty source in CAF** decodes to 648 frames of silence on Apple. frustbite
  reads it as 0 frames.
- **WebM** gives no tags, and tags cannot be written to it (the tag library
  has no Matroska support). Its duration may include up to one packet of tail
  padding.
- **m4a and ADTS**: `totalFrames` includes the 1024-frame AAC priming. It is
  exact for wav, flac, mp3 with a LAME/Xing header, vorbis, ogg-opus and alac;
  mp3 without that header is counted from the packets.
- **ID3v1 text** is decoded as Latin-1, so non-Latin titles in ID3v1-only files
  (for example CP1251 Cyrillic) show as mojibake. ID3v2 tags are unaffected.

## Async

`waveformAsync` and `decodeAsync` run on a background isolate on native
platforms, so the UI isolate stays free. On the web they only defer the work to
a later event-loop turn; it still runs on the main thread.

```dart
final waveform = await audio.waveformAsync(buckets: 200);
```

## Editing

`edit()` starts a lazy chain of operations; a terminal call runs it in one
native call and never changes the source:

```dart
final voice = Frustbite.fromFile('voice.m4a');
final clean = voice
    .edit()
    .trimSilence()
    .fadeIn(const Duration(milliseconds: 200))
    .fadeOut(const Duration(milliseconds: 500))
    .normalize()
    .render(); // a new Frustbite; or toWav() / saveWav(path)
clean.saveWav('voice.wav');
clean.dispose();
voice.dispose();
```

Operations: `trim`, `gain`, `normalize`, `fadeIn`, `fadeOut`, `resample`,
`toMono`, `toStereo`, `trimSilence`, `append` (with an optional crossfade) and
`mix`; `Frustbite.concat([...], crossfade: ...)` joins several sources, and
`detectSilence()` finds the pauses. `toWav`/`saveWav` write 16-bit, 24-bit or
32-bit float WAV, so `audio.toWav()` also converts any supported format to WAV.
On the web, `downloadWav` takes the place of `saveWav` (see
[Saving on the web](#saving-on-the-web)). Every terminal has an async form
(`renderAsync`, `toWavAsync`, `saveWavAsync`, `downloadWavAsync`). Editing
works in memory; see the
[Editing guide](https://sb-dor.github.io/frustbite/editing) for the semantics
of each operation.

## Encoding

`encode` and `saveAs` write WAV, FLAC or Opus. Both exist on `Frustbite` (a
source as it is) and on `AudioEdit` (the result of an edit), and each has an
async form, `encodeAsync` and `saveAsAsync`. What to write is an `AudioOutput`:

```dart
// Bytes in memory (every platform, the web included):
final voice = await clip
    .edit()
    .trimSilence()
    .normalize()
    .encodeAsync(AudioOutput.opusVoice());
final song = audio.encode(const AudioOutput.flac());

// Files (not on the web):
audio.saveAs('song.flac', const AudioOutput.flac(level: 8));
audio.saveAs('voice.caf', AudioOutput.opusVoice(container: OpusContainer.caf));
await audio
    .edit()
    .trim(end: const Duration(seconds: 30))
    .saveAsAsync('clip.ogg', AudioOutput.opusMusic(bitrate: 128000));
```

| Output | Settings |
| --- | --- |
| `AudioOutput.wav()` | `format`: `WavFormat.pcm16` (default), `pcm24` or `float32`. Same as `toWav`. |
| `AudioOutput.flac()` | `level` 0 to 8 (default 5), `bitDepth`: `FlacBitDepth.bits16` (default) or `bits24`. Lossless, up to 8 channels. |
| `AudioOutput.opusVoice()` | Mono, 24 kbps, speech mode. |
| `AudioOutput.opusMusic()` | The source's channels (up to 2), 96 kbps, music mode. |

The two Opus presets take `bitrate` (6000 to 510000 bits per second),
`container`, `complexity` (0 to 10, default 10) and `vbr` (default on);
`opusMusic` also takes `channels` (1 or 2). The container is
`OpusContainer.ogg` (default) or `OpusContainer.caf`. Settings out of range
throw `ArgumentError` when `encode` or `saveAs` is called.
`output.fileExtension` (`wav`, `flac`, `ogg`, `caf`) and `output.mimeType` help
name and send the result. `saveAs` does not look at the file name. `toWav` and
`saveWav` work as before.

An encoder that fails throws `EncodingException`.

Notes:

- Opus is always encoded at 48 kHz; a source at another rate is resampled first.
  The decoded length matches the source.
- Opus from a source with more than two channels: mono output averages them
  all; stereo output fails with `UnsupportedFormatException`. FLAC takes up to
  8 channels as they are.
- Everything is encoded in memory, as with WAV. Streaming is planned.
- The file has no tags unless you pass them: `tags:` and `cover:` (see
  [Tags](#tags)).
- On the web, `saveAs` throws `UnsupportedError`; use `downloadAs` (see
  [Saving on the web](#saving-on-the-web)), or `encode` for the bytes.

### Ogg or CAF for Opus

Opus in Ogg is the standard container: it plays on Android, in browsers, in
Telegram, WhatsApp and VLC. Apple is less sure. In tests on the iOS 26.5
simulator with frustbite's own files, FLAC and Opus in CAF played through
`AVAudioFile`, `AVAudioPlayer` and `AVPlayer` (the player that Flutter player
packages use). Opus in Ogg played through `AVPlayer`, but `AVAudioPlayer`
rejected a stereo music file, and support on older iOS versions is not
documented. Public sources put Opus in CAF at iOS 11 and later.

So: use CAF for a file that an iPhone plays without extra apps, and Ogg
everywhere else. frustbite reads both.

## Tags

`audio.tags` is an `AudioTags` with 11 fields: `title`, `artist`, `album`,
`albumArtist`, `genre`, `comment`, `year`, `track`, `trackTotal`, `disc` and
`discTotal`. Missing values are null. `audio.cover` is the embedded cover art
as an `AudioCover` (`data` and `mimeType`), or null. Both are read once and
cached. Tags are read from every format frustbite opens except WebM, Opus in
CAF included.

frustbite also writes tags: into the files it encodes, and into existing files
without touching the audio.

### Tags at save time

`encode`, `saveAs` and their async forms (on `Frustbite` and `AudioEdit`) take
`tags:` and `cover:`. The new file gets exactly what you pass; nothing is copied
from the source on its own, so keeping the tags of a converted file is one
argument each:

```dart
final song = Frustbite.fromFile('song.mp3');
song.saveAs(
  'song.flac',
  const AudioOutput.flac(),
  tags: song.tags,
  cover: song.cover,
);
final voice = clip.encode(
  AudioOutput.opusVoice(),
  tags: const AudioTags(title: 'Voice message 1'),
);
```

### Changing the tags of a file

`Frustbite.writeTags` takes the bytes of a whole audio file and returns them
with new tags; it works on every platform, the web included.
`Frustbite.writeTagsToFile` does the same for a file, into a new file (`to:`)
or into the file itself (`inPlace: true`). Exactly one of the two is needed.
Each has an async form (`writeTagsAsync`, `writeTagsToFileAsync`).

```dart
final audio = Frustbite.fromFile('song.mp3');
final fixed = audio.tags.copyWith(artist: 'Someone', year: 2024);
audio.dispose();

// Into a new file; song.mp3 stays as it is:
Frustbite.writeTagsToFile('song.mp3', fixed, to: 'song-fixed.mp3');

// Into song.mp3 itself:
Frustbite.writeTagsToFile('song.mp3', fixed, inPlace: true);

// Bytes in, bytes out (also on the web):
final tagged = Frustbite.writeTags(bytes, fixed);

// A new cover; or removeCover: true to remove every picture:
Frustbite.writeTagsToFile(
  'song.mp3',
  fixed,
  inPlace: true,
  cover: AudioCover(data: png, mimeType: 'image/png'),
);
```

- **The 11 fields are written exactly as given**, so a null field is removed
  from the file. Read, `copyWith`, write is the usual pattern. `copyWith`
  keeps a field for a null argument; to clear one, build a new `AudioTags`.
- **What you do not change stays.** A field whose value equals what `tags`
  reads from the file is left as it is, with every value it holds: a second
  genre, the full date `2019-05-12` behind `year: 2019`. Items outside the 11
  fields stay too: lyrics, ReplayGain, custom keys and comments with a
  description (such as the iTunes gapless data `iTunSMPB`; `comment` is the
  comment without a description). The decoded audio before and after is
  identical.
- **Cover**: `cover:` replaces the front cover and keeps other pictures (a
  back cover, a booklet); a file without a front cover gets one. `removeCover:
  true` removes every picture. With neither, the pictures stay as they are.
- **In place is safe.** The new file is written as a temporary file next to the
  destination (`.<name>.frustbite-<hex>.tmp`), synced, and renamed over it, so
  the destination changes all at once. An error leaves it as it was and
  removes the temporary file; a crash or a power cut midway leaves the old
  file whole too. A symlink is followed (the
  link stays a link). A read-only destination is left alone and throws
  `FrustbiteIoException`. The rename makes a new file, so hard links to the old
  one, its extended attributes and its owner and group are not carried over:
  the new file belongs to the user who writes it. An existing file at `to:` is
  replaced, as `saveAs` does.
- **Open `Frustbite` objects are not refreshed.** One opened on the file
  before the write still returns the old `tags` and `cover` (its audio is
  unchanged, so decoding stays correct). Open a new one to see the new tags.
- `to:` naming the same file as the source throws `ArgumentError` (use
  `inPlace: true`). The check compares normalised absolute paths only: a
  symlink or a different letter case naming the source is not caught, and the
  write then happens in place, still atomically.

| Format | Where the tags go | Cover |
| --- | --- | --- |
| MP3, AAC (ADTS) | ID3v2.4 | yes |
| MP4/M4A | `ilst` atoms | `covr` (untyped, so `cover:` replaces the first picture) |
| FLAC | Vorbis comments | `PICTURE` block |
| Ogg Opus, Ogg Vorbis | Vorbis comments | `METADATA_BLOCK_PICTURE` |
| WAV | an ID3v2 `id3 ` chunk and RIFF `INFO`; both are always written, a missing one is created | in ID3v2 |
| Opus in CAF | the CAF `info` chunk | not stored |
| WebM/Matroska | not supported (`UnsupportedFormatException`) | |

A file that carries several tags (for example ID3v1 and ID3v2 in one MP3) gets
the new values in every one of them, so no old value survives in a second tag;
the format's main tag is created when it is missing. In Opus CAF, frustbite
writes the keys Apple uses (`title`, `artist`, `album`, `genre`, `comments`,
`year`, `track number`), plus `album artist` and `disc number`, and keeps
other keys. Apple reads them (`afinfo -i`, AVFoundation). CAF has no standard
place for a picture, so `cover:` and `removeCover:` do nothing there. MP4
stores a JPEG, PNG, GIF or BMP cover with its type; another type (WebP, TIFF)
is stored untyped and reads back by its bytes.

A FLAC file that also carries an ID3v2 tag (not standard, but some taggers add
one) keeps that tag unchanged: lofty does not rewrite it. Its old values can
still show through: a field removed from the Vorbis comments may still read
from it, and `removeCover: true` leaves its picture.

The format is detected from the first bytes. An MP3 that starts with other
data before its first frame and has no ID3 tag needs
`format: AudioContainer.mp3`.

Invalid input throws `ArgumentError` before any native work: a string with
U+0000 (an empty or whitespace-only string counts as null), a `year` outside
1 to 9999, a `track`, `trackTotal`, `disc` or `discTotal` outside 1 to 65535,
an empty cover, a cover whose MIME type is neither `image/...` (a subtype of
printable ASCII without spaces) nor `application/octet-stream`, or both `cover:` and `removeCover: true`. Tags and
a cover read from a file always pass: a value outside these ranges reads as
null, and a cover of an unknown type reads as `application/octet-stream`.
WebM, unknown data and
an empty file throw `UnsupportedFormatException`; empty bytes passed to
`writeTags`, and truncated or corrupt data of a recognised format, throw
`DecodingException` (corrupt data whose first bytes are damaged is not
recognised, so it can be either). A tag write that fails throws
`EncodingException`, an empty `path` or `to` `InvalidPathException`, and a file
system error `FrustbiteIoException`.

Memory: `writeTags` holds the input and the result in memory. `writeTagsToFile`
rewrites MP3, AAC and FLAC in the file, in 64 KB steps, but reads MP4/M4A, WAV,
Ogg and CAF into memory whole. Bounded memory for those comes with streaming.

## Web

On the web, frustbite runs as `frustbite.wasm`, which has to sit next to your
page. The package carries it; one command copies it into your app's `web/`
directory. Run it from the root of your app (the directory with its
`pubspec.yaml`), and again after every frustbite upgrade, because the module
must match the package version:

```bash
dart run frustbite:setup_web
```

Then initialize before the first use, in a Flutter app before `runApp`:

```dart
await Frustbite.initialize(); // loads web/frustbite.wasm; a no-op elsewhere
final audio = Frustbite.fromMemory(bytes);
```

`flutter build web` copies `web/frustbite.wasm` into `build/web/`, so it ships
with the site. If `initialize` fails, its error says what to run. Other
locations (`--out` and `wasmUri`), manual download from the
[GitHub Releases](https://github.com/sb-dor/frustbite/releases) and
troubleshooting are in the
[WebAssembly guide](https://sb-dor.github.io/frustbite/webassembly).

### Saving on the web

A page cannot write files, so `saveWav` and `saveAs` throw `UnsupportedError`
on the web. Their web counterparts, `downloadWav` and `downloadAs` (and the
async forms, since 0.2.2), hand the result to the browser as a download:

```dart
await audio
    .edit()
    .trim(end: const Duration(seconds: 30))
    .downloadWavAsync('clip.wav'); // a file name, not a path
await audio.downloadAsAsync('song.flac', const AudioOutput.flac());
```

The browser picks the folder (usually its downloads folder, or one the user
chooses) and does not report whether the user kept the file. The methods
exist on `Frustbite` and `AudioEdit` and throw `UnsupportedError` on other
platforms, so pick the call by platform (`kIsWeb` in Flutter). For an upload
or other use, take the bytes with `toWav` or `encode`. More in the
[WebAssembly guide](https://sb-dor.github.io/frustbite/webassembly#save-a-file).

`fromFile` and `writeTagsToFile` throw `UnsupportedError` on the web too (use
`fromMemory` and `writeTags`). On pages whose CSP forbids
`unsafe-eval`, a Rust panic inside wasm under dart2wasm escapes as a raw
JavaScript error instead of `UnknownFrustbiteException`.

## Build options

By default (`source: auto`) the hook uses the bundled library. The build is
offline and hermetic: no network access and no Rust toolchain are needed, and
the hook rejects any library whose SHA-256 differs from `prebuilt/checksums.json`
with a "checksum mismatch" error (clear the pub cache entry and reinstall). To
check by hand, hash a file under `prebuilt/` and compare it with its entry in
that JSON. Every target ships one file name (`libfrustbite.so`,
`libfrustbite.dylib` or `frustbite.dll`), and only the directory
(`prebuilt/<os>-<arch>[-sim]/`) tells the targets apart.

Set user defines in your application's `pubspec.yaml`. The hook resolves the
library in this order:

1. `library: <path>` uses that file as is. It must exist. The file is unchecked: it gets no checksum and no build-time ABI check (only the runtime ABI check at the first call), `formats` cannot be combined with it, and a relative path resolves against the directory of the `pubspec.yaml` that sets the define, not the working directory.
2. `source` picks where the library comes from:
   - `auto` (default): the bundled library if there is one, else `cargo build`
     if the Rust crate and cargo are present, else a `StateError` that lists
     these options.
   - `prebuilt`: only the bundled library; an error if it is missing.
   - `build`: only `cargo build --release --locked` of the Rust crate.
   - `none`: add no library. The app then fails at the first Frustbite call
     with the "missing native library" error.
3. `formats` and `local_build: true` both mean `source: build`.

```yaml
hooks:
  user_defines:
    frustbite:
      # Your own build of the library; takes precedence over `source`.
      # library: /opt/frustbite/libfrustbite.so
      source: build
      # Optional, implies a source build: compile only these codecs.
      # Names: aac, alac, flac, mp3, opus, vorbis, wav.
      formats: [mp3, wav]
```

`source` also takes a map per OS, with an optional `default`. Keys are Dart OS
names (`android`, `ios`, `linux`, `macos`, `windows`); an unknown key or value is
an error, never a silent `auto`:

```yaml
hooks:
  user_defines:
    frustbite:
      source:
        default: prebuilt
        linux: build
```

Source builds work from the pub.dev package too: it carries the crate in
`rust/` (a repository checkout or git dependency uses `native/`). The hook
finds `cargo` on `PATH`, then in `$CARGO_HOME/bin`, then in `~/.cargo/bin`.
The crate pins its toolchain (`rust-toolchain.toml`), which rustup installs on
the first build.

## Prebuilt binaries

- Linux: built with `cargo zigbuild` against glibc 2.17, with libgcc linked
  statically; CI fails a build that needs a newer glibc. musl distributions
  such as Alpine are not supported.
- Android: 16 KB page-aligned; Apple: `@rpath/libfrustbite.dylib` install
  name; Windows: static C runtime.
- Every library passes `tool/verify_native.sh` in CI before a release.

## Performance

On an Apple M3 Pro, 180 s of 44.1 kHz stereo mp3 decodes in 98 ms. That is
roughly on par with the native `audio_decode` (0.91x) and 81x faster than the
pure-Dart `glint_audio_pure`. Resampling the same length to 48 kHz takes 176 ms. See [`packages/benchmark`](https://github.com/sb-dor/frustbite/blob/main/packages/benchmark/README.md)
for the full table, including the rows where Frustbite is slower.

## Roadmap

1. **Reading (0.0.2).** `fromFile`/`fromMemory`, `info`, `tags`,
   `cover`, `waveform`, `decode` and their async variants; web support.
2. **Editing (0.0.3).** `trim`, `concat` with crossfades, `gain`,
   `normalize`, `fadeIn`/`fadeOut`, `resample`, `toMono`/`toStereo`,
   `trimSilence`, `detectSilence` and `mix`, as a lazy pipeline run in one
   native call; WAV writing.
3. **Writing (0.1.0, 0.2.0).** FLAC and Opus encoders with `encode` and
   `saveAs` (0.1.0); tags at save time and tag writing without re-encoding,
   in memory or atomically on disk (0.2.0).
4. **Large files and CLI.** Streaming decode as a `Stream` of PCM chunks and a
   `frustbite info|waveform|convert|trim` command line tool.
5. **Publishing (done).** Releases with prebuilt binaries for all 12 native
   targets, and `frustbite.wasm` in the package (`dart run
   frustbite:setup_web`, 0.2.1) and on each GitHub Release.

## License

See [LICENSE](LICENSE). Third-party notices are in
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md); note that the bundled
`symphonia` decoders are MPL-2.0, and that file says where to get their source.
