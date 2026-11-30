import 'dart:convert';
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

/// The STREAMINFO block and audio frames of the fixture `tone.flac`, with
/// [comments] (`KEY=value`) and, when [pictureMime] is given, a front cover
/// [picture] in place of its other metadata.
Uint8List flacWith(
  List<String> comments, {
  String? pictureMime,
  List<int> picture = const [],
}) {
  final source = fixture('tone.flac');
  var at = 4;
  late List<int> streamInfo;
  while (true) {
    final header = source[at];
    final length =
        (source[at + 1] << 16) | (source[at + 2] << 8) | source[at + 3];
    if (header & 0x7F == 0) {
      streamInfo = source.sublist(at + 4, at + 4 + length);
    }
    at += 4 + length;
    if (header & 0x80 != 0) break;
  }
  final frames = source.sublist(at);

  List<int> le32(int n) => [n & 0xFF, n >> 8 & 0xFF, n >> 16 & 0xFF, n >> 24];
  List<int> be32(int n) => [n >> 24, n >> 16 & 0xFF, n >> 8 & 0xFF, n & 0xFF];
  List<int> le(List<int> bytes) => [...le32(bytes.length), ...bytes];
  List<int> be(List<int> bytes) => [...be32(bytes.length), ...bytes];

  final vendor = utf8.encode('frustbite test');
  final blocks = <(int, List<int>)>[
    (0, streamInfo),
    (
      4,
      [
        ...le(vendor),
        ...le32(comments.length),
        for (final comment in comments) ...le(utf8.encode(comment)),
      ],
    ),
    if (pictureMime != null)
      (
        6,
        [
          ...be32(3),
          ...be(ascii.encode(pictureMime)),
          ...be([]),
          ...be32(0),
          ...be32(0),
          ...be32(0),
          ...be32(0),
          ...be(picture),
        ],
      ),
  ];
  return Uint8List.fromList([
    ...ascii.encode('fLaC'),
    for (final (i, (type, body)) in blocks.indexed) ...[
      (i == blocks.length - 1 ? 0x80 : 0) | type,
      body.length >> 16,
      body.length >> 8 & 0xFF,
      body.length & 0xFF,
      ...body,
    ],
    ...frames,
  ]);
}

/// Whether [haystack] contains the UTF-8 of [needle].
bool containsText(List<int> haystack, String needle) {
  final bytes = utf8.encode(needle);
  outer:
  for (var i = 0; i + bytes.length <= haystack.length; i++) {
    for (var j = 0; j < bytes.length; j++) {
      if (haystack[i + j] != bytes[j]) continue outer;
    }
    return true;
  }
  return false;
}

/// A WebP header: enough for the reader to tell the type.
final webp = [
  ...ascii.encode('RIFF'), 0x1a, 0, 0, 0, ...ascii.encode('WEBPVP8L'), //
  0x0d, 0, 0, 0, 0x2f, 0, 0, 0, 0x10, 0x07, 0x10, 0x11, 0x11, 0x88, 0x88,
];

/// A TIFF header: enough for the reader to tell the type.
final tiff = [...ascii.encode('II*'), 0, 8, 0, 0, 0, 0, 0, 0, 0];

/// Files whose read tags or cover the writer once refused, by name.
Map<String, Uint8List> awkwardFiles() => {
  'flac webp cover': flacWith(
    ['TITLE=w'],
    pictureMime: 'image/webp',
    picture: webp,
  ),
  'flac tiff cover': flacWith(
    ['TITLE=t'],
    pictureMime: 'image/tiff',
    picture: tiff,
  ),
  'flac unknown cover': flacWith(
    ['TITLE=u'],
    pictureMime: 'image/x-unknown',
    picture: [1, 2, 3, 4],
  ),
  'flac track 70000': flacWith([
    'TITLE=n',
    'TRACKNUMBER=70000',
    'TRACKTOTAL=70001',
    'DISCNUMBER=65536',
  ]),
};

/// Every fixture, and the awkward files.
Map<String, Uint8List> everyFile() => {
  for (final file in Directory('test/fixtures').listSync().whereType<File>())
    if (!file.path.endsWith('.md'))
      file.uri.pathSegments.last: file.readAsBytesSync(),
  ...awkwardFiles(),
};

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
        'text cover': () => Frustbite.writeTags(
          bytes,
          written,
          cover: AudioCover(data: Uint8List(4), mimeType: 'text/plain'),
        ),
        for (final mime in [
          'image/a\u0000\u0003junk',
          'image/png x',
          'image/日本',
          'image/',
        ])
          'cover MIME ${mime.codeUnits}': () => Frustbite.writeTags(
            bytes,
            written,
            cover: AudioCover(data: Uint8List(4), mimeType: mime),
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
          cover: AudioCover(data: Uint8List(1), mimeType: 'text/plain'),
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
  group('read values write back', () {
    test('awkward files read as valid writer input', () {
      final webpCover = reopen(awkwardFiles()['flac webp cover']!).cover!;
      expect(webpCover.mimeType, 'image/webp');
      final tiffCover = reopen(awkwardFiles()['flac tiff cover']!).cover!;
      expect(tiffCover.mimeType, 'image/tiff');
      final unknown = reopen(awkwardFiles()['flac unknown cover']!).cover!;
      expect(unknown.mimeType, 'application/octet-stream');
      final numbers = reopen(awkwardFiles()['flac track 70000']!).tags;
      expect(numbers, const AudioTags(title: 'n'));
    });

    test('writeTags with the read tags and cover changes nothing read', () {
      var written = 0;
      for (final MapEntry(key: name, value: bytes) in everyFile().entries) {
        final Frustbite audio;
        try {
          audio = reopen(bytes);
        } on FrustbiteException {
          continue;
        }
        final (tags, cover) = (audio.tags, audio.cover);
        final Uint8List result;
        try {
          result = Frustbite.writeTags(bytes, tags, cover: cover);
        } on UnsupportedFormatException {
          continue;
        }
        written++;
        final back = reopen(result);
        expect(back.tags, tags, reason: name);
        expectCover(back.cover, cover);
      }
      expect(written, greaterThanOrEqualTo(10));
    });

    test('saveAs with the read tags and cover', () {
      final dir = tempDir();
      for (final MapEntry(key: name, value: bytes) in awkwardFiles().entries) {
        final song = reopen(bytes);
        final path = '${dir.path}/out.flac';
        song.saveAs(
          path,
          const AudioOutput.flac(),
          tags: song.tags,
          cover: song.cover,
        );
        final saved = reopenFile(path);
        expect(saved.tags, song.tags, reason: name);
        expectCover(saved.cover, song.cover);
      }
    });

    test('items outside the 11 fields and unchanged values stay', () {
      final bytes = flacWith([
        'TITLE=old',
        'GENRE=Rock',
        'GENRE=Pop',
        'DATE=2019-05-12',
        'REPLAYGAIN_TRACK_GAIN=-6.50 dB',
      ]);
      final tags = reopen(bytes).tags;
      expect(tags, const AudioTags(title: 'old', genre: 'Rock', year: 2019));
      final result = Frustbite.writeTags(bytes, tags.copyWith(title: 'new'));
      expect(reopen(result).tags, tags.copyWith(title: 'new'));
      for (final kept in [
        'GENRE=Pop',
        'DATE=2019-05-12',
        'REPLAYGAIN_TRACK_GAIN=-6.50 dB',
      ]) {
        expect(containsText(result, kept), isTrue, reason: kept);
      }
      final newYear = Frustbite.writeTags(bytes, tags.copyWith(year: 2020));
      expect(reopen(newYear).tags.year, 2020);
      expect(containsText(newYear, 'DATE=2019-05-12'), isFalse);
      expect(containsText(newYear, 'GENRE=Pop'), isTrue);
    });

    test('any image MIME type and application/octet-stream are accepted', () {
      for (final mime in [
        'image/webp',
        'image/tiff',
        'image/x-icon',
        'application/octet-stream',
      ]) {
        final cover = AudioCover(
          data: Uint8List.fromList(webp),
          mimeType: mime,
        );
        final result = Frustbite.writeTags(
          fixture('tone.flac'),
          written,
          cover: cover,
        );
        expect(reopen(result).cover!.data, cover.data, reason: mime);
      }
    });
  });
}
