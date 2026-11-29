@TestOn('mac-os')
library;

import 'dart:io';

import 'package:frustbite/frustbite.dart';
import 'package:test/test.dart';

/// Apple's own decoder (CoreAudio, through `afconvert` and `afinfo`) must read
/// what frustbite writes. Runs in the macOS CI job only.
void main() {
  late Directory dir;
  late Frustbite tone;
  late double sourceSeconds;

  setUpAll(() {
    dir = Directory.systemTemp.createTempSync('frustbite_apple_');
    tone = Frustbite.fromMemory(
      File('test/fixtures/tone.wav').readAsBytesSync(),
    );
    sourceSeconds = tone.info.totalFrames / tone.info.sampleRate;
  });

  tearDownAll(() {
    tone.dispose();
    dir.deleteSync(recursive: true);
  });

  final cases = <String, (String, AudioOutput)>{
    'opus voice caf': (
      'voice.caf',
      AudioOutput.opusVoice(container: OpusContainer.caf),
    ),
    'opus music caf': (
      'music.caf',
      AudioOutput.opusMusic(container: OpusContainer.caf),
    ),
    'opus voice ogg': ('voice.opus', AudioOutput.opusVoice()),
    'flac': ('tone.flac', const AudioOutput.flac()),
  };

  for (final entry in cases.entries) {
    test('Apple decodes ${entry.key}', () {
      final (name, output) = entry.value;
      final path = '${dir.path}/$name';
      tone.saveAs(path, output);

      final out = '$path.wav';
      final convert = Process.runSync('afconvert', [
        '-f',
        'WAVE',
        '-d',
        'LEI16',
        path,
        out,
      ]);
      expect(convert.exitCode, 0, reason: '${convert.stderr}');
      expect(File(out).lengthSync(), greaterThan(44));

      final info = Process.runSync('afinfo', [path]);
      expect(info.exitCode, 0, reason: '${info.stderr}');
      final match = RegExp(
        r'estimated duration:\s*([0-9.]+) sec',
      ).firstMatch('${info.stdout}');
      expect(match, isNotNull, reason: '${info.stdout}');
      expect(double.parse(match!.group(1)!), closeTo(sourceSeconds, 0.01));
    });
  }
}
