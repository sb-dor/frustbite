// AUTO GENERATED FILE, DO NOT EDIT.
//
// Generated from native/include/frustbite.h by tool/generate_bindings.dart.

/// Result of every fallible Frustbite function.
///
/// New codes may be added in minor versions, so do not switch exhaustively over this
/// without a default case.
enum FrustbiteErrorCode {
  /// The operation succeeded.
  success(0),

  /// The provided path is empty, malformed, or refers to a non-existent file.
  invalidPath(1),

  /// The audio format is not recognised or not supported by this build.
  unsupportedFormat(2),

  /// The audio bytes are corrupt or do not match the expected format.
  decodingError(3),

  /// An underlying I/O operation (read/write) failed.
  ioError(4),

  /// A handle or output pointer was null, or the handle has been freed.
  invalidPointer(5),

  /// A scalar parameter is out of range.
  invalidParameter(6),

  /// Encoding the audio failed.
  encodingError(7),

  /// An unclassified error occurred.
  unknown(99);

  const FrustbiteErrorCode(this.value);

  final int value;

  static FrustbiteErrorCode fromValue(int value) => values.firstWhere(
    (e) => e.value == value,
    orElse: () => FrustbiteErrorCode.unknown,
  );
}

/// Container formats. Values are part of the ABI.
enum FrustbiteContainer {
  /// MPEG audio stream.
  mp3(0),

  /// ISO MP4 / M4A.
  mp4(1),

  /// Native FLAC.
  flac(2),

  /// Ogg.
  ogg(3),

  /// RIFF WAVE.
  wav(4),

  /// Matroska / WebM.
  mkv(5),

  /// Raw AAC in ADTS frames.
  adts(6),

  /// Apple Core Audio Format.
  caf(7);

  const FrustbiteContainer(this.value);

  final int value;

  static FrustbiteContainer fromValue(int value) => values.firstWhere(
    (e) => e.value == value,
    orElse: () =>
        throw ArgumentError.value(value, 'value', 'Unknown FrustbiteContainer'),
  );
}

/// Audio codecs. Values are part of the ABI.
enum FrustbiteCodec {
  /// MPEG-1/2 Layer III.
  mp3(0),

  /// AAC-LC.
  aac(1),

  /// Apple Lossless.
  alac(2),

  /// FLAC.
  flac(3),

  /// Vorbis.
  vorbis(4),

  /// Opus.
  opus(5),

  /// Uncompressed PCM.
  pcm(6);

  const FrustbiteCodec(this.value);

  final int value;

  static FrustbiteCodec fromValue(int value) => values.firstWhere(
    (e) => e.value == value,
    orElse: () =>
        throw ArgumentError.value(value, 'value', 'Unknown FrustbiteCodec'),
  );
}

/// How a bucket's amplitude is computed. Values are part of the ABI.
enum FrustbiteWaveformMode {
  /// Largest absolute sample value.
  peak(0),

  /// Root mean square.
  rms(1);

  const FrustbiteWaveformMode(this.value);

  final int value;

  static FrustbiteWaveformMode fromValue(int value) => values.firstWhere(
    (e) => e.value == value,
    orElse: () => throw ArgumentError.value(
      value,
      'value',
      'Unknown FrustbiteWaveformMode',
    ),
  );
}

/// Sample format of a written WAV. Values are part of the ABI.
enum FrustbiteWavFormat {
  /// 16-bit signed integer PCM.
  pcm16(0),

  /// 24-bit signed integer PCM.
  pcm24(1),

  /// 32-bit IEEE float, values outside [-1, 1] kept as they are.
  float32(2);

  const FrustbiteWavFormat(this.value);

  final int value;

  static FrustbiteWavFormat fromValue(int value) => values.firstWhere(
    (e) => e.value == value,
    orElse: () =>
        throw ArgumentError.value(value, 'value', 'Unknown FrustbiteWavFormat'),
  );
}
