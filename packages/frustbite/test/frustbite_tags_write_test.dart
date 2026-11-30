import 'dart:io';
import 'dart:typed_data';

import 'package:frustbite/frustbite.dart';
import 'package:test/test.dart';

Uint8List fixture(String name) => File('test/fixtures/$name').readAsBytesSync();

Frustbite reopen(Uint8List bytes) {
  final audio = Frustbite.fromMemory(bytes);
  addTearDown(audio.dispose);
  return audio;
}

Frustbite reopenFile(String path) {
  final audio = Frustbite.fromFile(path);
  addTearDown(audio.dispose);
  return audio;
}

Directory tempDir() {
  final dir = Directory.systemTemp.createTempSync('frustbite_tags_write_');
  addTearDown(() => dir.deleteSync(recursive: true));
  return dir;
}

/// [path] relative to the current directory (with `..` segments).
String relativeToCurrent(String path) {
  List<String> parts(String p) =>
      File(p).absolute.uri.pathSegments.where((s) => s.isNotEmpty).toList();
  final from = parts(Directory.current.path);
  final to = parts(path);
  var common = 0;
  while (common < from.length &&
      common < to.length &&
      from[common] == to[common]) {
    common++;
  }
  return [
    for (var i = common; i < from.length; i++) '..',
    ...to.skip(common),
  ].join(Platform.pathSeparator);
}

/// Copies the fixture [name] into [dir]; returns the copy's path.
String copyFixture(Directory dir, String name) =>
    File('test/fixtures/$name').copySync('${dir.path}/$name').path;

/// The 64x64 PNG cover of the tagged fixtures.
AudioCover pngCover() => reopen(fixture('tone.mp3')).cover!;

/// Not a real JPEG: lofty stores cover bytes unchecked.
final jpegCover = AudioCover(
  data: Uint8List.fromList([0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4, 0xFF, 0xD9]),
  mimeType: 'image/jpeg',
);

final written = AudioTags(
  title: 'Привет 🎵',
  artist: 'Artist',
  album: 'Album',
  albumArtist: 'Album Artist',
  genre: 'Genre',
  comment: 'c' * 2000,
  year: 2026,
  track: 3,
  trackTotal: 12,
  disc: 1,
  discTotal: 2,
);

/// Fixtures whose tags can be written, and whether they keep a cover.
const writable = {
  'tone.mp3': true,
  'tone.m4a': true,
  'tone.aac': true,
  'tone.flac': true,
  'tone.ogg': true,
  'tone.opus': true,
  'tone.wav': true,
  'tone_apple.caf': false,
};

void expectCover(AudioCover? actual, AudioCover? expected) {
  if (expected == null) {
    expect(actual, isNull);
  } else {
    expect(actual, isNotNull);
    expect(actual!.data, expected.data);
    expect(actual.mimeType, expected.mimeType);
  }
}

void main() {
  group('AudioTags', () {
    test('copyWith replaces only given fields', () {
      final copy = written.copyWith(artist: 'Someone', disc: 2);
      expect(copy.artist, 'Someone');
      expect(copy.disc, 2);
      expect(copy.title, written.title);
      expect(copy.album, written.album);
      expect(copy.albumArtist, written.albumArtist);
      expect(copy.genre, written.genre);
      expect(copy.comment, written.comment);
      expect(copy.year, written.year);
      expect(copy.track, written.track);
      expect(copy.trackTotal, written.trackTotal);
      expect(copy.discTotal, written.discTotal);
      expect(written.copyWith(), written);
      expect(AudioTags.empty.copyWith(title: 'T'), const AudioTags(title: 'T'));
    });

    test('== and hashCode', () {
      final same = written.copyWith();
      expect(identical(same, written), isFalse);
      expect(same, written);
      expect(same.hashCode, written.hashCode);
      expect(const AudioTags(), AudioTags.empty);
      expect(const AudioTags().hashCode, AudioTags.empty.hashCode);
      expect(written.copyWith(year: 2025), isNot(written));
      expect(written.copyWith(comment: 'x'), isNot(written));
      expect(const AudioTags(track: 1), isNot(const AudioTags(disc: 1)));
    });
  });

  group('writeTags', () {
    test('round-trips on every writable fixture', () {
      final cover = pngCover();
      for (final MapEntry(key: name, value: keepsCover) in writable.entries) {
        final result = Frustbite.writeTags(
          fixture(name),
          written,
          cover: cover,
        );
        final audio = reopen(result);
        expect(audio.tags, written, reason: name);
        expectCover(audio.cover, keepsCover ? cover : null);
      }
    });

    test('keeps the decoded audio', () {
      for (final name in ['tone.flac', 'tone.wav', 'tone.opus']) {
        final before = reopen(fixture(name)).decode().samples;
        final result = Frustbite.writeTags(fixture(name), written);
        expect(reopen(result).decode().samples, before, reason: name);
      }
    });

    test('a null field removes it', () {
      final first = Frustbite.writeTags(
        fixture('tone.flac'),
        const AudioTags(title: 'T', artist: 'A'),
      );
      final second = Frustbite.writeTags(first, const AudioTags(title: 'T'));
      expect(reopen(second).tags, const AudioTags(title: 'T'));
    });

    test('a whitespace-only string counts as null', () {
      final result = Frustbite.writeTags(
        fixture('tone.flac'),
        const AudioTags(title: '  ', artist: 'A'),
      );
      expect(reopen(result).tags, const AudioTags(artist: 'A'));
    });

    test('cover keep / set / removeCover', () {
      final original = reopen(fixture('tone.mp3')).cover!;
      final kept = Frustbite.writeTags(fixture('tone.mp3'), written);
      expectCover(reopen(kept).cover, original);

      final set = Frustbite.writeTags(kept, written, cover: jpegCover);
      expectCover(reopen(set).cover, jpegCover);

      final removed = Frustbite.writeTags(set, written, removeCover: true);
      expect(reopen(removed).cover, isNull);
      expect(reopen(removed).tags, written);
    });

    test('cover with removeCover throws ArgumentError', () {
      expect(
        () => Frustbite.writeTags(
          fixture('tone.mp3'),
          written,
          cover: jpegCover,
          removeCover: true,
        ),
        throwsArgumentError,
      );
    });

    test('format hint', () {
      final result = Frustbite.writeTags(
        fixture('tone.flac'),
        written,
        format: AudioContainer.flac,
      );
      expect(reopen(result).tags, written);
    });

    test('invalid values throw ArgumentError before any native call', () {
      // corrupt.bin fails natively, so ArgumentError proves no call happened.
      final bytes = fixture('corrupt.bin');
      final bad = <String, void Function()>{
        'year 0': () => Frustbite.writeTags(bytes, const AudioTags(year: 0)),
        'year 10000': () =>
            Frustbite.writeTags(bytes, const AudioTags(year: 10000)),
        'track 65536': () =>
            Frustbite.writeTags(bytes, const AudioTags(track: 65536)),
        'track 0': () => Frustbite.writeTags(bytes, const AudioTags(track: 0)),
        'trackTotal 0': () =>
            Frustbite.writeTags(bytes, const AudioTags(trackTotal: 0)),
        'disc 65536': () =>
            Frustbite.writeTags(bytes, const AudioTags(disc: 65536)),
        'discTotal 65536': () =>
            Frustbite.writeTags(bytes, const AudioTags(discTotal: 65536)),
        'NUL in title': () =>
            Frustbite.writeTags(bytes, const AudioTags(title: 'a\u0000b')),
        'NUL in comment': () =>
            Frustbite.writeTags(bytes, const AudioTags(comment: '\u0000')),
        'empty cover': () => Frustbite.writeTags(
          bytes,
          written,
          cover: AudioCover(data: Uint8List(0), mimeType: 'image/png'),
        ),
        'webp cover': () => Frustbite.writeTags(
          bytes,
          written,
          cover: AudioCover(data: Uint8List(4), mimeType: 'image/webp'),
        ),
      };
      for (final MapEntry(key: name, value: call) in bad.entries) {
        expect(call, throwsArgumentError, reason: name);
      }
    });

    test('errors', () {
      expect(
        () => Frustbite.writeTags(fixture('tone.webm'), written),
        throwsA(isA<UnsupportedFormatException>()),
      );
      expect(
        () => Frustbite.writeTags(fixture('corrupt.bin'), written),
        throwsA(
          anyOf(isA<DecodingException>(), isA<UnsupportedFormatException>()),
        ),
      );
      expect(
        () => Frustbite.writeTags(Uint8List(0), written),
        throwsA(isA<DecodingException>()),
      );
    });

    test('writeTagsAsync equals writeTags', () async {
      final cover = pngCover();
      final bytes = fixture('tone.m4a');
      final result = await Frustbite.writeTagsAsync(
        bytes,
        written,
        cover: cover,
        format: AudioContainer.mp4,
      );
      expect(result, Frustbite.writeTags(bytes, written, cover: cover));
      expect(reopen(result).tags, written);
      await expectLater(
        Frustbite.writeTagsAsync(fixture('tone.webm'), written),
        throwsA(isA<UnsupportedFormatException>()),
      );
      await expectLater(
        Frustbite.writeTagsAsync(bytes, const AudioTags(year: 0)),
        throwsArgumentError,
      );
    });
  });

  group('writeTagsToFile', () {
    test('to writes a new file and leaves the source unchanged', () {
      final dir = tempDir();
      final src = copyFixture(dir, 'tone.mp3');
      final before = File(src).readAsBytesSync();
      final dst = '${dir.path}/out.mp3';
      Frustbite.writeTagsToFile(src, written, to: dst);
      expect(File(src).readAsBytesSync(), before);
      expect(reopenFile(dst).tags, written);
      expect(reopenFile(src).tags.title, 'frustbite tone');
    });

    test('to replaces an existing file', () {
      final dir = tempDir();
      final src = copyFixture(dir, 'tone.flac');
      final dst = '${dir.path}/out.flac';
      File(dst).writeAsStringSync('old content');
      Frustbite.writeTagsToFile(src, written, to: dst);
      expect(reopenFile(dst).tags, written);
    });

    test('inPlace changes the file', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.flac');
      final cover = pngCover();
      Frustbite.writeTagsToFile(path, written, inPlace: true, cover: jpegCover);
      final audio = reopenFile(path);
      expect(audio.tags, written);
      expectCover(audio.cover, jpegCover);
      Frustbite.writeTagsToFile(path, written, inPlace: true, cover: cover);
      expectCover(reopenFile(path).cover, cover);
      Frustbite.writeTagsToFile(
        path,
        written,
        inPlace: true,
        removeCover: true,
        format: AudioContainer.flac,
      );
      expect(reopenFile(path).cover, isNull);
    });

    test('needs exactly one of to and inPlace', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.flac');
      expect(
        () => Frustbite.writeTagsToFile(path, written),
        throwsArgumentError,
      );
      expect(
        () => Frustbite.writeTagsToFile(
          path,
          written,
          to: '${dir.path}/out.flac',
          inPlace: true,
        ),
        throwsArgumentError,
      );
      expect(File('${dir.path}/out.flac').existsSync(), isFalse);
    });

    test('to equal to path throws ArgumentError', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.flac');
      final before = File(path).readAsBytesSync();
      for (final to in [
        path,
        '${dir.path}/./tone.flac',
        '${dir.path}/sub/../tone.flac',
      ]) {
        expect(
          () => Frustbite.writeTagsToFile(path, written, to: to),
          throwsA(
            isA<ArgumentError>().having(
              (e) => e.message,
              'message',
              contains('inPlace'),
            ),
          ),
          reason: to,
        );
      }
      // Relative against absolute, on the temporary copy.
      expect(
        () => Frustbite.writeTagsToFile(
          relativeToCurrent(path),
          written,
          to: File(path).absolute.path,
        ),
        throwsArgumentError,
      );
      expect(File(path).readAsBytesSync(), before);
    });

    test('validation happens before any file is touched', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.flac');
      final before = File(path).readAsBytesSync();
      expect(
        () => Frustbite.writeTagsToFile(
          path,
          const AudioTags(year: 0),
          inPlace: true,
        ),
        throwsArgumentError,
      );
      expect(
        () => Frustbite.writeTagsToFile(
          path,
          written,
          inPlace: true,
          cover: jpegCover,
          removeCover: true,
        ),
        throwsArgumentError,
      );
      expect(File(path).readAsBytesSync(), before);
    });

    test('corrupt.bin in place fails and leaves the file unchanged', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'corrupt.bin');
      final before = File(path).readAsBytesSync();
      expect(
        () => Frustbite.writeTagsToFile(path, written, inPlace: true),
        throwsA(
          anyOf(isA<DecodingException>(), isA<UnsupportedFormatException>()),
        ),
      );
      expect(File(path).readAsBytesSync(), before);
      expect(
        dir.listSync().map((e) => e.path).where((p) => p.contains('.tmp')),
        isEmpty,
      );
    });

    test('tone.webm throws UnsupportedFormatException', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.webm');
      expect(
        () => Frustbite.writeTagsToFile(path, written, inPlace: true),
        throwsA(isA<UnsupportedFormatException>()),
      );
    });

    test('a missing file throws FrustbiteIoException', () {
      final dir = tempDir();
      final missing = '${dir.path}/missing.mp3';
      expect(
        () => Frustbite.writeTagsToFile(missing, written, inPlace: true),
        throwsA(isA<FrustbiteIoException>()),
      );
      expect(
        () => Frustbite.writeTagsToFile(
          missing,
          written,
          to: '${dir.path}/out.mp3',
        ),
        throwsA(isA<FrustbiteIoException>()),
      );
    });

    test('open handle keeps old tags', () {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.mp3');
      final old = reopenFile(path);
      expect(old.tags.title, 'frustbite tone');
      Frustbite.writeTagsToFile(path, written, inPlace: true);
      expect(old.tags.title, 'frustbite tone');
      expect(reopenFile(path).tags, written);
      // The audio is unchanged, so the old handle still decodes.
      expect(old.decode().channels, 2);
    });

    test('writeTagsToFileAsync', () async {
      final dir = tempDir();
      final path = copyFixture(dir, 'tone.m4a');
      final dst = '${dir.path}/out.m4a';
      await Frustbite.writeTagsToFileAsync(path, written, to: dst);
      expect(reopenFile(dst).tags, written);
      await Frustbite.writeTagsToFileAsync(
        path,
        written,
        inPlace: true,
        removeCover: true,
      );
      expect(reopenFile(path).tags, written);
      expect(reopenFile(path).cover, isNull);
      await expectLater(
        Frustbite.writeTagsToFileAsync(path, written),
        throwsArgumentError,
      );
      await expectLater(
        Frustbite.writeTagsToFileAsync(path, written, to: path),
        throwsArgumentError,
      );
      await expectLater(
        Frustbite.writeTagsToFileAsync(
          '${dir.path}/missing.mp3',
          written,
          inPlace: true,
        ),
        throwsA(isA<FrustbiteIoException>()),
      );
    });
  });

  group('save time', () {
    final outputs = <String, (AudioOutput, bool)>{
      'wav': (const AudioOutput.wav(), true),
      'flac': (const AudioOutput.flac(), true),
      'ogg': (AudioOutput.opusVoice(), true),
      'caf': (AudioOutput.opusVoice(container: OpusContainer.caf), false),
    };

    test('saveAs with tags', () {
      final dir = tempDir();
      final tone = reopen(fixture('tone.wav'));
      final cover = pngCover();
      for (final MapEntry(key: name, value: (output, keepsCover))
          in outputs.entries) {
        final path = '${dir.path}/out.$name';
        tone.saveAs(path, output, tags: written, cover: cover);
        final audio = reopenFile(path);
        expect(audio.tags, written, reason: name);
        expectCover(audio.cover, keepsCover ? cover : null);
        expect(audio.info.totalFrames, greaterThan(0), reason: name);
      }
    });

    test('encode on an edit with tags', () {
      final tone = reopen(fixture('tone.flac'));
      final cover = pngCover();
      for (final MapEntry(key: name, value: (output, keepsCover))
          in outputs.entries) {
        final bytes = tone.edit().toMono().encode(
          output,
          tags: written,
          cover: cover,
        );
        final audio = reopen(bytes);
        expect(audio.tags, written, reason: name);
        expectCover(audio.cover, keepsCover ? cover : null);
      }
    });

    test('a cover alone, and tags alone', () {
      final tone = reopen(fixture('tone.wav'));
      final cover = pngCover();
      final coverOnly = reopen(
        tone.encode(const AudioOutput.flac(), cover: cover),
      );
      expect(coverOnly.tags, AudioTags.empty);
      expectCover(coverOnly.cover, cover);
      final tagsOnly = reopen(
        tone.encode(const AudioOutput.flac(), tags: written),
      );
      expect(tagsOnly.tags, written);
      expect(tagsOnly.cover, isNull);
    });

    test('nothing is copied from the source', () {
      final tone = reopen(fixture('tone.flac'));
      final plain = reopen(tone.encode(const AudioOutput.flac()));
      expect(plain.tags, AudioTags.empty);
      expect(plain.cover, isNull);
    });

    test('encode without tags is byte-identical', () {
      final tone = reopen(fixture('tone.wav'));
      for (final (output, _) in outputs.values) {
        expect(
          tone.encode(output),
          tone.encode(output, tags: null, cover: null),
        );
      }
    });

    test('invalid tags throw ArgumentError before encoding', () {
      final tone = reopen(fixture('tone.wav'));
      expect(
        () => tone.encode(
          const AudioOutput.flac(),
          tags: const AudioTags(year: 0),
        ),
        throwsArgumentError,
      );
      expect(
        () => tone.edit().encode(
          const AudioOutput.flac(),
          cover: AudioCover(data: Uint8List(1), mimeType: 'image/webp'),
        ),
        throwsArgumentError,
      );
      final dir = tempDir();
      final path = '${dir.path}/out.flac';
      expect(
        () => tone.saveAs(
          path,
          const AudioOutput.flac(),
          tags: const AudioTags(track: 0),
        ),
        throwsArgumentError,
      );
      expect(File(path).existsSync(), isFalse);
    });

    test('empty edit with tags', () {
      final tone = reopen(fixture('tone.wav'));
      final empty = tone.edit().trim(end: Duration.zero);
      for (final MapEntry(key: name, value: (output, _)) in outputs.entries) {
        if (output is FlacOutput) continue;
        final audio = reopen(empty.encode(output, tags: written));
        expect(audio.tags, written, reason: name);
        expect(audio.info.totalFrames, 0, reason: name);
      }
      // Known limitation: frustbite cannot open a 0-frame FLAC, tagged or
      // not. The write itself succeeds and adds the tags. When opening empty
      // FLAC is fixed, this fails: then check the tags and 0 frames as above.
      bool opens(Uint8List bytes) {
        try {
          Frustbite.fromMemory(bytes).dispose();
          return true;
        } on FrustbiteException {
          return false;
        }
      }

      final plain = empty.encode(const AudioOutput.flac());
      final tagged = empty.encode(const AudioOutput.flac(), tags: written);
      expect(String.fromCharCodes(tagged.take(4)), 'fLaC');
      expect(tagged.length, greaterThan(plain.length));
      expect(opens(plain), isFalse);
      expect(opens(tagged), isFalse);
    });

    test('async forms', () async {
      final dir = tempDir();
      final tone = reopen(fixture('tone.wav'));
      final cover = pngCover();
      final encoded = reopen(
        await tone.encodeAsync(
          const AudioOutput.flac(),
          tags: written,
          cover: cover,
        ),
      );
      expect(encoded.tags, written);
      expectCover(encoded.cover, cover);
      final edited = reopen(
        await tone
            .edit()
            .gain(-3)
            .encodeAsync(AudioOutput.opusVoice(), tags: written),
      );
      expect(edited.tags, written);

      final path = '${dir.path}/out.caf';
      await tone.saveAsAsync(
        path,
        AudioOutput.opusVoice(container: OpusContainer.caf),
        tags: written,
        cover: cover,
      );
      expect(reopenFile(path).tags, written);
      expect(reopenFile(path).cover, isNull);

      final editPath = '${dir.path}/edit.wav';
      await tone.edit().toMono().saveAsAsync(
        editPath,
        const AudioOutput.wav(),
        tags: written,
      );
      expect(reopenFile(editPath).tags, written);

      await expectLater(
        tone.encodeAsync(
          const AudioOutput.flac(),
          tags: const AudioTags(year: 0),
        ),
        throwsArgumentError,
      );
    });
  });
}
