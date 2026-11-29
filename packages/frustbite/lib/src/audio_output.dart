import 'audio_enums.dart';

/// Bit depth of a FLAC file.
enum FlacBitDepth {
  /// 16-bit samples, like a CD.
  bits16,

  /// 24-bit samples.
  bits24,
}

/// Container of an Opus file.
enum OpusContainer {
  /// Ogg Opus (`.ogg`, `audio/ogg`): the common web and desktop format.
  ogg,

  /// Core Audio Format (`.caf`, `audio/x-caf`): the layout Apple's
  /// `afconvert` writes, which iOS and macOS play.
  caf,
}

/// What an Opus stream is tuned for.
enum OpusApplication {
  /// Speech: Opus's VoIP application.
  voice,

  /// Music and other general audio: Opus's audio application.
  music,
}

/// The file format and settings an edit is encoded to with `encode`,
/// `encodeAsync`, `saveAs` or `saveAsAsync`.
///
/// ```dart
/// final flac = audio.encode(const AudioOutput.flac(level: 8));
/// final voice = audio.edit().toMono().encode(AudioOutput.opusVoice());
/// audio.saveAs('voice.caf', AudioOutput.opusVoice(container: OpusContainer.caf));
/// ```
///
/// Settings are checked when the output is encoded: an out-of-range value
/// throws [ArgumentError] from `encode`, `encodeAsync`, `saveAs` and
/// `saveAsAsync` (the factories are `const`, so they cannot check earlier).
///
/// Opus is always encoded at 48 kHz in 20 ms frames: a source at another
/// rate is resampled first, and the decoded length equals the source length
/// after that resampling. More than two output channels fail with an
/// unsupported-format error.
sealed class AudioOutput {
  const AudioOutput._();

  /// A WAV file in [format].
  const factory AudioOutput.wav({WavFormat format}) = WavOutput;

  /// A FLAC file: lossless, up to 8 channels.
  ///
  /// [level] is the compression level, 0 (fastest) to 8 (smallest); the file
  /// decodes identically at every level.
  const factory AudioOutput.flac({int level, FlacBitDepth bitDepth}) =
      FlacOutput;

  /// An Opus file tuned for speech: mono, the voice application.
  ///
  /// [bitrate] is in bits per second (6 000 to 510 000), [complexity] runs
  /// 0 to 10 (higher is slower and better) and [vbr] turns variable bitrate on.
  factory AudioOutput.opusVoice({
    int bitrate = 24000,
    OpusContainer container = OpusContainer.ogg,
    int complexity = 10,
    bool vbr = true,
  }) => OpusOutput(
    application: OpusApplication.voice,
    channels: 1,
    bitrate: bitrate,
    container: container,
    complexity: complexity,
    vbr: vbr,
  );

  /// An Opus file tuned for music: the audio application, keeping the source's
  /// channels (mono or stereo) unless [channels] (1 or 2) says otherwise.
  factory AudioOutput.opusMusic({
    int bitrate = 96000,
    int? channels,
    OpusContainer container = OpusContainer.ogg,
    int complexity = 10,
    bool vbr = true,
  }) => OpusOutput(
    application: OpusApplication.music,
    channels: channels,
    bitrate: bitrate,
    container: container,
    complexity: complexity,
    vbr: vbr,
  );

  /// The extension of the files this output writes, without the dot: `wav`,
  /// `flac`, `ogg` or `caf`.
  String get fileExtension;

  /// The media type of the files this output writes: `audio/wav`,
  /// `audio/flac`, `audio/ogg` or `audio/x-caf`.
  String get mimeType;
}

/// A WAV file; see [AudioOutput.wav].
final class WavOutput extends AudioOutput {
  /// Creates a WAV output in [format].
  const WavOutput({this.format = WavFormat.pcm16}) : super._();

  /// The sample format.
  final WavFormat format;

  @override
  String get fileExtension => 'wav';

  @override
  String get mimeType => 'audio/wav';
}

/// A FLAC file; see [AudioOutput.flac].
final class FlacOutput extends AudioOutput {
  /// Creates a FLAC output.
  const FlacOutput({this.level = 5, this.bitDepth = FlacBitDepth.bits16})
    : super._();

  /// The compression level, 0 to 8.
  final int level;

  /// The sample bit depth.
  final FlacBitDepth bitDepth;

  @override
  String get fileExtension => 'flac';

  @override
  String get mimeType => 'audio/flac';
}

/// An Opus file; see [AudioOutput.opusVoice] and [AudioOutput.opusMusic].
final class OpusOutput extends AudioOutput {
  /// Creates an Opus output.
  const OpusOutput({
    required this.application,
    this.channels,
    this.bitrate = 96000,
    this.container = OpusContainer.ogg,
    this.complexity = 10,
    this.vbr = true,
  }) : super._();

  /// What the stream is tuned for.
  final OpusApplication application;

  /// The output channels (1 or 2), or null to keep the source's.
  final int? channels;

  /// The target bitrate in bits per second, 6 000 to 510 000.
  final int bitrate;

  /// The file container.
  final OpusContainer container;

  /// The encoder effort, 0 (fastest) to 10 (best quality).
  final int complexity;

  /// Whether the bitrate may vary with the signal.
  final bool vbr;

  @override
  String get fileExtension => switch (container) {
    OpusContainer.ogg => 'ogg',
    OpusContainer.caf => 'caf',
  };

  @override
  String get mimeType => switch (container) {
    OpusContainer.ogg => 'audio/ogg',
    OpusContainer.caf => 'audio/x-caf',
  };
}

/// The JSON the native encoder takes for [output]. Checks the settings and
/// throws [RangeError] when one is out of range. Not exported.
Map<String, Object?> outputJson(AudioOutput output) => switch (output) {
  WavOutput(:final format) => {'format': 'wav', 'sample': format.name},
  FlacOutput(:final level, :final bitDepth) => () {
    RangeError.checkValueInInterval(level, 0, 8, 'level');
    return {
      'format': 'flac',
      'level': level,
      'bits': switch (bitDepth) {
        FlacBitDepth.bits16 => 16,
        FlacBitDepth.bits24 => 24,
      },
    };
  }(),
  OpusOutput() => _opusJson(output),
};

Map<String, Object?> _opusJson(OpusOutput output) {
  RangeError.checkValueInInterval(output.bitrate, 6000, 510000, 'bitrate');
  RangeError.checkValueInInterval(output.complexity, 0, 10, 'complexity');
  final channels = output.channels;
  if (channels != null) {
    RangeError.checkValueInInterval(channels, 1, 2, 'channels');
  }
  return {
    'format': 'opus',
    'application': switch (output.application) {
      OpusApplication.voice => 'voip',
      OpusApplication.music => 'audio',
    },
    'channels': channels,
    'bitrate': output.bitrate,
    'container': output.container.name,
    'complexity': output.complexity,
    'vbr': output.vbr,
  };
}
