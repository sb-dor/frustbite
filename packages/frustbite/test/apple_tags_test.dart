@TestOn('mac-os')
library;

import 'dart:io';

import 'package:frustbite/frustbite.dart';
import 'package:test/test.dart';

/// Apple's own tool (`afinfo -i`, CoreAudio) must read the tags frustbite
/// writes: the CAF `info` chunk and the FLAC Vorbis comments. Runs in the macOS
/// CI job only.
void main() {
  late Directory dir;
  late Frustbite tone;

  setUpAll(() {
    dir = Directory.systemTemp.createTempSync('frustbite_apple_tags_');
    tone = Frustbite.fromMemory(
      File('test/fixtures/tone.wav').readAsBytesSync(),
    );
  });

  tearDownAll(() {
    tone.dispose();
    dir.deleteSync(recursive: true);
  });

  const tags = AudioTags(title: 'Голосовое 1', artist: 'frustbite');

  /// The value on the `info dictionary:` line for [key], e.g.
  /// `    title                            : "Голосовое 1"`.
  String? infoValue(String output, String key) {
    final start = output.indexOf('info dictionary:');
    if (start < 0) return null;
    final match = RegExp(
      '^\\s*$key\\s*:\\s*"(.*)"\\s*\$',
      multiLine: true,
    ).firstMatch(output.substring(start));
    return match?.group(1);
  }

  final cases = <String, (String, AudioOutput)>{
    'opus voice caf': (
      'voice.caf',
      AudioOutput.opusVoice(container: OpusContainer.caf),
    ),
    'flac': ('tone.flac', const AudioOutput.flac()),
  };

  for (final entry in cases.entries) {
    test('Apple reads ${entry.key} tags', () {
      final (name, output) = entry.value;
      final path = '${dir.path}/$name';
      tone.saveAs(path, output, tags: tags);

      final info = Process.runSync('afinfo', ['-i', path]);
      expect(info.exitCode, 0, reason: '${info.stderr}');
      final text = '${info.stdout}';
      expect(infoValue(text, 'title'), 'Голосовое 1', reason: text);
      expect(infoValue(text, 'artist'), 'frustbite', reason: text);
    });
  }
}
