import 'dart:convert';
import 'dart:typed_data';

import 'audio_enums.dart';
import 'audio_info.dart';
import 'audio_output.dart';
import 'audio_pcm.dart';
import 'audio_tags.dart';
import 'backend.dart';
import 'enums.dart';
import 'frustbite_exception.dart';
import 'silence_range.dart';
import 'waveform.dart';

part 'audio_edit.dart';

/// An opened audio source, backed by Rust on native and web platforms.
///
/// Call [dispose] when done. Finalizers are only a safety net. Using a
/// disposed instance throws [StateError]. On web, await [initialize] first.
///
/// ```dart
/// final audio = Frustbite.fromFile('song.mp3');
/// print(audio.info.duration);
/// final peaks = audio.waveform(buckets: 200);
/// audio.dispose();
/// ```
final class Frustbite {
  Frustbite._(this._backend);

  final BackendAudio _backend;
  bool _isDisposed = false;
  AudioInfo? _info;
  AudioTags? _tags;
  AudioCover? _cover;
  bool _coverRead = false;

  /// Async operations in flight. `this` stays referenced by the running async
  /// method, so the finalizer cannot run before they complete.
  int _busy = 0;

  static void _checkBuckets(int buckets) {
    if (buckets < 1 || buckets > 100000) {
      throw frustbiteError(
        FrustbiteErrorCode.invalidParameter,
        'buckets must be in 1..100000',
      );
    }
  }

  /// ABI version of the loaded native library, verified against this package.
  static int get abiVersion => BackendAudio.abiVersion;

  /// Loads the WASM module on web; a no-op on native platforms.
  ///
  /// On web, call and await this before any other use, or that use throws
  /// [StateError]. With no argument, `frustbite.wasm` is fetched relative to
  /// the document's base URL (in a Flutter app, next to `index.html`; `dart
  /// run frustbite:setup_web` puts it there). Pass [wasmUri] (relative URLs
  /// resolve the same way) or [wasmBytes] (not both) to load it from
  /// elsewhere. Throws [StateError] if the module cannot be loaded or does not
  /// match this package's ABI; a failed load can be retried. If the engine
  /// traps (reported as [UnknownFrustbiteException]), every later call throws
  /// [StateError] until this is called again, which loads a fresh instance;
  /// objects opened before the trap stay unusable.
  static Future<void> initialize({Uri? wasmUri, Uint8List? wasmBytes}) =>
      BackendAudio.initialize(wasmUri: wasmUri, wasmBytes: wasmBytes);

  /// Opens audio from [bytes]. The container is detected from the content;
  /// [format] is only an advisory hint, and a wrong hint is not an error.
  ///
  /// Throws [DecodingException] if [bytes] is empty or corrupt, and
  /// [UnsupportedFormatException] if the format is not supported.
  factory Frustbite.fromMemory(Uint8List bytes, {AudioContainer? format}) {
    if (bytes.isEmpty) {
      throw frustbiteError(
        FrustbiteErrorCode.decodingError,
        'input buffer is empty',
      );
    }
    return Frustbite._(BackendAudio.fromMemory(bytes, format));
  }

  /// Opens audio from the file at [path]. [format] is only an advisory hint:
  /// content detection wins, and a wrong hint is not an error.
  ///
  /// Throws [InvalidPathException] if the path is empty or missing. On web it
  /// always throws [UnsupportedError], before any other check; use
  /// [Frustbite.fromMemory] instead.
  factory Frustbite.fromFile(String path, {AudioContainer? format}) {
    BackendAudio.ensureFilesSupported();
    if (path.trim().isEmpty) {
      throw frustbiteError(FrustbiteErrorCode.invalidPath, 'path is empty');
    }
    return Frustbite._(BackendAudio.fromFile(path, format));
  }

  /// Whether [dispose] has been called.
  bool get isDisposed => _isDisposed;

  void _checkDisposed() {
    if (_isDisposed) throw StateError('Frustbite has been disposed');
  }

  /// Stream description (cached).
  AudioInfo get info {
    _checkDisposed();
    return _info ??= _backend.info();
  }

  /// Metadata tags (cached). Empty when the source has none.
  AudioTags get tags {
    _checkDisposed();
    return _tags ??= _backend.tags();
  }

  /// Embedded cover art (cached), or null.
  AudioCover? get cover {
    _checkDisposed();
    if (!_coverRead) {
      _cover = _backend.cover();
      _coverRead = true;
    }
    return _cover;
  }

  /// Summarises the source into [buckets] amplitudes in `[0, 1]`.
  ///
  /// Decodes the whole source; heavy for long files. Throws
  /// [InvalidParameterException] unless [buckets] is in 1..100000.
  Waveform waveform({
    int buckets = 100,
    WaveformMode mode = WaveformMode.peak,
    bool perChannel = false,
  }) {
    _checkDisposed();
    _checkBuckets(buckets);
    return _backend.waveform(buckets, mode, perChannel);
  }

  /// Decodes the whole source to interleaved f32 PCM. Heavy for long files.
  AudioPcm decode() {
    _checkDisposed();
    return _backend.decode();
  }

  /// Like [waveform], but runs on a background isolate. On web, where wasm
  /// memory cannot be shared with another isolate, it runs on the same thread
  /// in a later event-loop turn.
  ///
  /// [dispose] throws [StateError] while this is in flight.
  Future<Waveform> waveformAsync({
    int buckets = 100,
    WaveformMode mode = WaveformMode.peak,
    bool perChannel = false,
  }) async {
    _checkDisposed();
    _checkBuckets(buckets);
    _busy++;
    try {
      return await _backend.waveformAsync(buckets, mode, perChannel);
    } finally {
      _busy--;
    }
  }

  /// Like [decode], but runs on a background isolate (on web: in a later
  /// event-loop turn, as with [waveformAsync]).
  ///
  /// [dispose] throws [StateError] while this is in flight.
  Future<AudioPcm> decodeAsync() async {
    _checkDisposed();
    _busy++;
    try {
      return await _backend.decodeAsync();
    } finally {
      _busy--;
    }
  }

  /// Starts a lazy edit of this audio; see [AudioEdit]. This instance is not
  /// changed: the edit's terminal call returns a new result.
  AudioEdit edit() {
    _checkDisposed();
    return AudioEdit._(this, const [], const []);
  }

  /// An edit that plays [parts] one after another, each converted to the
  /// sample rate and channel count of the first. With a [crossfade],
  /// neighbours overlap by that much. Throws [ArgumentError] if [parts] is
  /// empty.
  static AudioEdit concat(
    List<Frustbite> parts, {
    Duration crossfade = Duration.zero,
  }) {
    if (parts.isEmpty) throw ArgumentError.value(parts, 'parts', 'is empty');
    var edit = parts.first.edit();
    for (final part in parts.skip(1)) {
      edit = edit.append(part, crossfade: crossfade);
    }
    return edit;
  }

  /// Encodes the whole audio in [output]'s format (WAV, FLAC or Opus): a
  /// converter from any supported format. Heavy for long files.
  ///
  /// The file gets exactly [tags] and [cover]; null means none. Tags are not
  /// copied from this source: to keep them, pass them on.
  ///
  /// ```dart
  /// final flac = song.encode(
  ///   const AudioOutput.flac(),
  ///   tags: song.tags,
  ///   cover: song.cover,
  /// );
  /// ```
  ///
  /// See [AudioEdit.encode] for the errors.
  Uint8List encode(AudioOutput output, {AudioTags? tags, AudioCover? cover}) =>
      edit().encode(output, tags: tags, cover: cover);

  /// Like [encode], on a background isolate (on web: in a later event-loop
  /// turn).
  Future<Uint8List> encodeAsync(
    AudioOutput output, {
    AudioTags? tags,
    AudioCover? cover,
  }) => edit().encodeAsync(output, tags: tags, cover: cover);

  /// Writes the whole audio to [path] in [output]'s format, with [tags] and
  /// [cover] as for [encode]. Throws [FrustbiteIoException] when the file
  /// cannot be written. On web it throws [UnsupportedError]; use
  /// [downloadAs] (or [encode] for the bytes).
  void saveAs(
    String path,
    AudioOutput output, {
    AudioTags? tags,
    AudioCover? cover,
  }) => edit().saveAs(path, output, tags: tags, cover: cover);

  /// Like [saveAs], encoding on a background isolate.
  Future<void> saveAsAsync(
    String path,
    AudioOutput output, {
    AudioTags? tags,
    AudioCover? cover,
  }) => edit().saveAsAsync(path, output, tags: tags, cover: cover);

  /// Lets the browser download the whole audio in [output]'s format as a
  /// file named [fileName], with [tags] and [cover] as for [encode]. Web
  /// only; see [AudioEdit.downloadAs].
  void downloadAs(
    String fileName,
    AudioOutput output, {
    AudioTags? tags,
    AudioCover? cover,
  }) => edit().downloadAs(fileName, output, tags: tags, cover: cover);

  /// Like [downloadAs], encoding as [encodeAsync] does.
  Future<void> downloadAsAsync(
    String fileName,
    AudioOutput output, {
    AudioTags? tags,
    AudioCover? cover,
  }) => edit().downloadAsAsync(fileName, output, tags: tags, cover: cover);

  /// Returns [bytes] (a whole audio file) with its tags rewritten: the 11
  /// fields of [tags] are written exactly as given, so a null field is
  /// removed. A field equal to what reading the file reports is left as it
  /// is (with its extra values or full date), and so is every item outside
  /// the 11 fields. Read, [AudioTags.copyWith], write:
  ///
  /// ```dart
  /// final fixed = Frustbite.writeTags(
  ///   bytes,
  ///   audio.tags.copyWith(artist: 'Someone'),
  /// );
  /// ```
  ///
  /// [cover] replaces the front cover (other pictures stay); `removeCover:
  /// true` removes every picture; with neither the pictures are kept. Opus in
  /// CAF stores no cover, so there both are no-ops. [format] is the same
  /// optional container hint [Frustbite.fromMemory] takes. The decoded audio
  /// is unchanged.
  ///
  /// Throws [ArgumentError], before any native call, when both [cover] and
  /// [removeCover] are given, a string contains U+0000 (an empty or
  /// whitespace-only string counts as null), `year` is outside 1..9999,
  /// `track`, `trackTotal`, `disc` or `discTotal` is outside 1..65535, or the
  /// cover is empty or its MIME type is neither `image/...` nor
  /// `application/octet-stream` (tags and cover read from a file always pass).
  /// Throws [UnsupportedFormatException] for Matroska/WebM and
  /// unknown data, [DecodingException] when [bytes] is empty or cannot be
  /// parsed, and [EncodingException] when the tags cannot be written.
  static Uint8List writeTags(
    Uint8List bytes,
    AudioTags tags, {
    AudioCover? cover,
    bool removeCover = false,
    AudioContainer? format,
  }) {
    final request = tagsRequestJson(
      tags,
      cover: cover,
      removeCover: removeCover,
      format: format,
    );
    _checkTagInput(bytes);
    return BackendAudio.writeTags(bytes, request, cover?.data);
  }

  /// Like [writeTags], on a background isolate (on web: in a later event-loop
  /// turn).
  static Future<Uint8List> writeTagsAsync(
    Uint8List bytes,
    AudioTags tags, {
    AudioCover? cover,
    bool removeCover = false,
    AudioContainer? format,
  }) async {
    final request = tagsRequestJson(
      tags,
      cover: cover,
      removeCover: removeCover,
      format: format,
    );
    _checkTagInput(bytes);
    return BackendAudio.writeTagsAsync(bytes, request, cover?.data);
  }

  static void _checkTagInput(Uint8List bytes) {
    if (bytes.isEmpty) {
      throw frustbiteError(
        FrustbiteErrorCode.decodingError,
        'input buffer is empty',
      );
    }
  }

  /// Rewrites the tags of the file at [path], as [writeTags] does, into the
  /// new file [to] or, with `inPlace: true`, into [path] itself. Exactly one
  /// of the two is needed; [to] naming [path] itself is an [ArgumentError]
  /// (use `inPlace: true`). The comparison is by normalised absolute path
  /// only: a symlink or a different letter case naming [path] is not
  /// detected, and the write then happens in place, atomically. An existing
  /// file at [to] is replaced, as [saveAs] does.
  ///
  /// The result appears all at once: a temporary file is written next to
  /// the destination and renamed over it, so on an error the destination is
  /// left as it was. MP4, WAV, Ogg and CAF files are read into memory whole
  /// to be rewritten; other formats are rewritten in the file.
  ///
  /// Open [Frustbite] objects are not refreshed: one opened on the file
  /// before still returns the old [tags] and [cover] (its audio is unchanged,
  /// so decoding stays correct). Open a new one to see the new tags.
  ///
  /// Throws as [writeTags] does (an empty file is unknown data:
  /// [UnsupportedFormatException]), [InvalidPathException] when [path] or
  /// [to] is empty, and [FrustbiteIoException] when a file cannot be read or
  /// written (a missing file or folder, a read-only destination). On web it
  /// throws [UnsupportedError]; use [writeTags].
  static void writeTagsToFile(
    String path,
    AudioTags tags, {
    String? to,
    bool inPlace = false,
    AudioCover? cover,
    bool removeCover = false,
    AudioContainer? format,
  }) {
    final request = tagsRequestJson(
      tags,
      cover: cover,
      removeCover: removeCover,
      format: format,
    );
    final dst = _tagsDestination(path, to, inPlace);
    BackendAudio.writeTagsFile(path, dst, request, cover?.data);
  }

  /// Like [writeTagsToFile], on a background isolate.
  static Future<void> writeTagsToFileAsync(
    String path,
    AudioTags tags, {
    String? to,
    bool inPlace = false,
    AudioCover? cover,
    bool removeCover = false,
    AudioContainer? format,
  }) async {
    final request = tagsRequestJson(
      tags,
      cover: cover,
      removeCover: removeCover,
      format: format,
    );
    final dst = _tagsDestination(path, to, inPlace);
    await BackendAudio.writeTagsFileAsync(path, dst, request, cover?.data);
  }

  /// The destination of [writeTagsToFile]: [path] itself in place, else [to].
  static String _tagsDestination(String path, String? to, bool inPlace) {
    if (inPlace) {
      if (to != null) {
        throw ArgumentError('Pass to or inPlace: true, not both');
      }
      return path;
    }
    if (to == null) {
      throw ArgumentError('Pass to (a new file) or inPlace: true');
    }
    // Absolute and without `.` / `..` segments; no dart:io on the web.
    Uri normalized(String value) =>
        Uri.base.resolveUri(Uri.file(value)).normalizePath();
    if (normalized(to) == normalized(path)) {
      throw ArgumentError.value(
        to,
        'to',
        'is the same file as path; use inPlace: true',
      );
    }
    return to;
  }

  /// Encodes the whole audio as a WAV file in [format]: a converter from any
  /// supported format to WAV. Heavy for long files.
  Uint8List toWav({WavFormat format = WavFormat.pcm16}) =>
      edit().toWav(format: format);

  /// Like [toWav], on a background isolate (on web: in a later event-loop
  /// turn).
  Future<Uint8List> toWavAsync({WavFormat format = WavFormat.pcm16}) =>
      edit().toWavAsync(format: format);

  /// Writes the whole audio to [path] as WAV. Throws [FrustbiteIoException]
  /// when the file cannot be written. On web it throws [UnsupportedError];
  /// use [downloadWav] (or [toWav] for the bytes).
  void saveWav(String path, {WavFormat format = WavFormat.pcm16}) =>
      edit().saveWav(path, format: format);

  /// Like [saveWav], encoding on a background isolate.
  Future<void> saveWavAsync(
    String path, {
    WavFormat format = WavFormat.pcm16,
  }) => edit().saveWavAsync(path, format: format);

  /// Lets the browser download the whole audio as a WAV file in [format],
  /// named [fileName]. Web only; see [AudioEdit.downloadWav].
  void downloadWav(String fileName, {WavFormat format = WavFormat.pcm16}) =>
      edit().downloadWav(fileName, format: format);

  /// Like [downloadWav], encoding as [toWavAsync] does.
  Future<void> downloadWavAsync(
    String fileName, {
    WavFormat format = WavFormat.pcm16,
  }) => edit().downloadWavAsync(fileName, format: format);

  static int _silenceMs(double thresholdDb, Duration minDuration) {
    if (!thresholdDb.isFinite || thresholdDb > 0) {
      throw frustbiteError(
        FrustbiteErrorCode.invalidParameter,
        'thresholdDb must be finite and <= 0',
      );
    }
    final ms = minDuration.inMilliseconds;
    if (minDuration.isNegative || ms > 0xFFFFFFFF) {
      throw frustbiteError(
        FrustbiteErrorCode.invalidParameter,
        'minDuration must be in 0..4294967295 ms',
      );
    }
    return ms;
  }

  /// Finds the silent stretches: runs of at least [minDuration] in which
  /// every channel stays below [thresholdDb] dBFS (`<= 0`). Use it to split
  /// a recording at pauses. Decodes the whole source without keeping it in
  /// memory.
  List<SilenceRange> detectSilence({
    double thresholdDb = -50,
    Duration minDuration = const Duration(milliseconds: 500),
  }) {
    _checkDisposed();
    return _backend.detectSilence(
      thresholdDb,
      _silenceMs(thresholdDb, minDuration),
    );
  }

  /// Like [detectSilence], on a background isolate (on web: in a later
  /// event-loop turn).
  Future<List<SilenceRange>> detectSilenceAsync({
    double thresholdDb = -50,
    Duration minDuration = const Duration(milliseconds: 500),
  }) async {
    _checkDisposed();
    final ms = _silenceMs(thresholdDb, minDuration);
    _busy++;
    try {
      return await _backend.detectSilenceAsync(thresholdDb, ms);
    } finally {
      _busy--;
    }
  }

  /// Releases the native resources. Safe to call more than once.
  void dispose() {
    if (_isDisposed) return;
    if (_busy > 0) {
      throw StateError('Cannot dispose while an async operation is running');
    }
    _isDisposed = true;
    _backend.dispose();
  }
}
