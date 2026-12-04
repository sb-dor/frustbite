import 'dart:io';
import 'dart:typed_data';

import 'package:frustbite/frustbite.dart';
import 'package:test/test.dart';

Uint8List fixture(String name) => File('test/fixtures/$name').readAsBytesSync();

Frustbite open(String name) {
  final audio = Frustbite.fromMemory(fixture(name));
  addTearDown(audio.dispose);
  return audio;
}

Frustbite reopen(Uint8List bytes) {
  final audio = Frustbite.fromMemory(bytes);
  addTearDown(audio.dispose);
  return audio;
}

/// A 16-bit PCM WAV with [channels] channels of 0.1 s of a quiet tone.
Uint8List multichannelWav(int channels) {
  const rate = 8000;
  const frames = 800;
  final data = ByteData(frames * channels * 2);
  for (var i = 0; i < frames * channels; i++) {
    data.setInt16(i * 2, (i % 40) * 100 - 2000, Endian.little);
  }
  final header = ByteData(44);
  void tag(int at, String text) {
    for (var i = 0; i < 4; i++) {
      header.setUint8(at + i, text.codeUnitAt(i));
    }
  }

  tag(0, 'RIFF');
  header.setUint32(4, 36 + data.lengthInBytes, Endian.little);
  tag(8, 'WAVE');
  tag(12, 'fmt ');
  header.setUint32(16, 16, Endian.little);
  header.setUint16(20, 1, Endian.little);
  header.setUint16(22, channels, Endian.little);
  header.setUint32(24, rate, Endian.little);
  header.setUint32(28, rate * channels * 2, Endian.little);
  header.setUint16(32, channels * 2, Endian.little);
  header.setUint16(34, 16, Endian.little);
  tag(36, 'data');
  header.setUint32(40, data.lengthInBytes, Endian.little);
  return Uint8List.fromList([
    ...header.buffer.asUint8List(),
    ...data.buffer.asUint8List(),
  ]);
}

void main() {
  test('stereo Opus from more than two channels is unsupported', () {
    final surround = reopen(multichannelWav(6));
    expect(surround.info.channels, 6);
    for (final output in [
      AudioOutput.opusMusic(channels: 2),
      AudioOutput.opusMusic(),
    ]) {
      expect(
        () => surround.encode(output),
        throwsA(isA<UnsupportedFormatException>()),
      );
    }
    final voice = reopen(surround.encode(AudioOutput.opusVoice()));
    expect(voice.info.channels, 1);
    expect(voice.info.codec, AudioCodec.opus);
  });

  test('flac round trip', () {
    final tone = open('tone.wav');
    final back = reopen(tone.encode(const AudioOutput.flac()));
    expect(back.info.container, AudioContainer.flac);
    expect(back.info.codec, AudioCodec.flac);
    expect(back.decode().samples, tone.decode().samples);
  });

  test('opus voice and music', () {
    final tone = open('tone.wav');
    final expected = (tone.info.totalFrames * 48000 / tone.info.sampleRate)
        .round();
    final voice = reopen(tone.encode(AudioOutput.opusVoice()));
    expect(voice.info.codec, AudioCodec.opus);
    expect(voice.info.container, AudioContainer.ogg);
    expect(voice.info.channels, 1);
    expect(voice.info.totalFrames, expected);
    final music = reopen(tone.encode(AudioOutput.opusMusic()));
    expect(music.info.codec, AudioCodec.opus);
    expect(music.info.channels, 2);
    expect(music.info.totalFrames, expected);
    final mono = reopen(tone.encode(AudioOutput.opusMusic(channels: 1)));
    expect(mono.info.channels, 1);
  });

  test('caf container', () {
    final tone = open('tone.wav');
    final back = reopen(
      tone.encode(AudioOutput.opusVoice(container: OpusContainer.caf)),
    );
    expect(back.info.container, AudioContainer.caf);
    expect(back.info.codec, AudioCodec.opus);
  });

  test('edit then encode', () {
    final tone = open('tone.wav');
    final half = reopen(
      tone
          .edit()
          .trim(end: const Duration(milliseconds: 1500))
          .encode(const AudioOutput.flac()),
    );
    expect(half.info.totalFrames, 66150);
  });

  test('saveAs writes the file', () async {
    final tone = open('tone.wav');
    final dir = Directory.systemTemp.createTempSync('frustbite_encode');
    addTearDown(() => dir.deleteSync(recursive: true));
    const output = AudioOutput.flac();
    final bytes = tone.encode(output);
    final sync = '${dir.path}/a.flac';
    tone.saveAs(sync, output);
    expect(File(sync).readAsBytesSync(), bytes);
    final async = '${dir.path}/b.flac';
    await tone.edit().saveAsAsync(async, output);
    expect(File(async).readAsBytesSync(), bytes);
    final viaFrustbite = '${dir.path}/c.flac';
    await tone.saveAsAsync(viaFrustbite, output);
    expect(File(viaFrustbite).readAsBytesSync(), bytes);
  });

  test('async equals sync', () async {
    final tone = open('tone.wav');
    const output = AudioOutput.flac(level: 8, bitDepth: FlacBitDepth.bits24);
    expect(await tone.encodeAsync(output), tone.encode(output));
    expect(await tone.edit().encodeAsync(output), tone.encode(output));
  });

  test('argument checks happen when encoding', () async {
    final tone = open('tone.wav');
    final bad = <AudioOutput>[
      const AudioOutput.flac(level: 9),
      const AudioOutput.flac(level: -1),
      AudioOutput.opusVoice(bitrate: 5000),
      AudioOutput.opusVoice(bitrate: 510001),
      AudioOutput.opusMusic(channels: 3),
      AudioOutput.opusMusic(channels: 0),
      AudioOutput.opusVoice(complexity: 11),
      AudioOutput.opusVoice(complexity: -1),
    ];
    for (final output in bad) {
      expect(() => tone.encode(output), throwsArgumentError);
      await expectLater(tone.encodeAsync(output), throwsArgumentError);
      expect(() => tone.saveAs('unused.out', output), throwsArgumentError);
    }
    // Construction itself never throws.
    expect(const AudioOutput.flac(level: 9), isA<FlacOutput>());
  });

  test('downloadAs is web only, before any other check', () async {
    final tone = open('tone.wav');
    expect(
      () => tone.downloadAs('out.flac', const AudioOutput.flac()),
      throwsUnsupportedError,
    );
    expect(
      () => tone.edit().downloadAs('', const AudioOutput.flac(level: 9)),
      throwsUnsupportedError,
    );
    await expectLater(
      tone.downloadAsAsync('out.flac', const AudioOutput.flac()),
      throwsUnsupportedError,
    );
  });

  test('wav output equals toWav', () {
    final tone = open('tone.wav');
    expect(
      tone.encode(const AudioOutput.wav(format: WavFormat.pcm24)),
      tone.toWav(format: WavFormat.pcm24),
    );
    expect(tone.encode(const AudioOutput.wav()), tone.toWav());
    expect(
      tone.edit().encode(const AudioOutput.wav(format: WavFormat.float32)),
      tone.toWav(format: WavFormat.float32),
    );
  });

  test('file extension and media type', () {
    expect(const AudioOutput.wav().fileExtension, 'wav');
    expect(const AudioOutput.wav().mimeType, 'audio/wav');
    expect(const AudioOutput.flac().fileExtension, 'flac');
    expect(const AudioOutput.flac().mimeType, 'audio/flac');
    expect(AudioOutput.opusVoice().fileExtension, 'ogg');
    expect(AudioOutput.opusVoice().mimeType, 'audio/ogg');
    final caf = AudioOutput.opusMusic(container: OpusContainer.caf);
    expect(caf.fileExtension, 'caf');
    expect(caf.mimeType, 'audio/x-caf');
  });

  test('disposed and busy', () async {
    final disposed = Frustbite.fromMemory(fixture('tone.wav'));
    disposed.dispose();
    expect(() => disposed.encode(const AudioOutput.flac()), throwsStateError);
    // Like toWavAsync: Frustbite.edit() throws at once.
    expect(
      () => disposed.encodeAsync(const AudioOutput.flac()),
      throwsStateError,
    );
    final tone = Frustbite.fromMemory(fixture('tone.wav'));
    final future = tone.encodeAsync(const AudioOutput.flac());
    expect(tone.dispose, throwsStateError);
    expect(await future, isNotEmpty);
    tone.dispose();
  });

  test('empty source encodes to a valid file', () {
    final tone = open('tone.wav');
    final empty = tone.edit().trim(start: const Duration(seconds: 9));
    final flac = empty.encode(const AudioOutput.flac());
    // frustbite cannot reopen an empty FLAC (decoder limitation).
    expect(String.fromCharCodes(flac.sublist(0, 4)), 'fLaC');
    for (final container in OpusContainer.values) {
      final opus = reopen(
        empty.encode(AudioOutput.opusVoice(container: container)),
      );
      expect(opus.info.totalFrames, 0);
      expect(opus.info.codec, AudioCodec.opus);
    }
  });
}
