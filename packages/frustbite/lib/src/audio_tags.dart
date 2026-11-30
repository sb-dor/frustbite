import 'dart:convert';
import 'dart:typed_data';

import 'audio_enums.dart';

/// Metadata tags of an audio source. Missing values are null.
final class AudioTags {
  const AudioTags({
    this.title,
    this.artist,
    this.album,
    this.albumArtist,
    this.genre,
    this.comment,
    this.year,
    this.track,
    this.trackTotal,
    this.disc,
    this.discTotal,
  });

  /// Tags of a source that has none.
  static const empty = AudioTags();

  final String? title, artist, album, albumArtist, genre, comment;
  final int? year, track, trackTotal, disc, discTotal;

  /// A copy with the given fields replaced. A null argument keeps the
  /// current value; to clear a field, build a new [AudioTags].
  ///
  /// ```dart
  /// final fixed = audio.tags.copyWith(artist: 'Someone');
  /// ```
  AudioTags copyWith({
    String? title,
    String? artist,
    String? album,
    String? albumArtist,
    String? genre,
    String? comment,
    int? year,
    int? track,
    int? trackTotal,
    int? disc,
    int? discTotal,
  }) => AudioTags(
    title: title ?? this.title,
    artist: artist ?? this.artist,
    album: album ?? this.album,
    albumArtist: albumArtist ?? this.albumArtist,
    genre: genre ?? this.genre,
    comment: comment ?? this.comment,
    year: year ?? this.year,
    track: track ?? this.track,
    trackTotal: trackTotal ?? this.trackTotal,
    disc: disc ?? this.disc,
    discTotal: discTotal ?? this.discTotal,
  );

  /// Whether [other] is an [AudioTags] with the same 11 fields.
  @override
  bool operator ==(Object other) =>
      other is AudioTags &&
      other.title == title &&
      other.artist == artist &&
      other.album == album &&
      other.albumArtist == albumArtist &&
      other.genre == genre &&
      other.comment == comment &&
      other.year == year &&
      other.track == track &&
      other.trackTotal == trackTotal &&
      other.disc == disc &&
      other.discTotal == discTotal;

  @override
  int get hashCode => Object.hash(
    title,
    artist,
    album,
    albumArtist,
    genre,
    comment,
    year,
    track,
    trackTotal,
    disc,
    discTotal,
  );

  @override
  String toString() =>
      'AudioTags(title: $title, artist: $artist, '
      'album: $album, year: $year)';
}

/// Parses the JSON object produced by the engine. Not exported.
AudioTags audioTagsFromJson(Map<String, Object?> json) => AudioTags(
  title: json['title'] as String?,
  artist: json['artist'] as String?,
  album: json['album'] as String?,
  albumArtist: json['albumArtist'] as String?,
  genre: json['genre'] as String?,
  comment: json['comment'] as String?,
  year: (json['year'] as num?)?.toInt(),
  track: (json['track'] as num?)?.toInt(),
  trackTotal: (json['trackTotal'] as num?)?.toInt(),
  disc: (json['disc'] as num?)?.toInt(),
  discTotal: (json['discTotal'] as num?)?.toInt(),
);

/// Embedded cover art.
final class AudioCover {
  const AudioCover({required this.data, required this.mimeType});

  /// Encoded image bytes.
  final Uint8List data;

  /// MIME type such as `image/png`.
  final String mimeType;
}

/// Whether a tag write accepts a cover of type [mimeType]: any image type,
/// and the `application/octet-stream` the reader reports for bytes it does not
/// recognise, so a cover read from a file can always be written back. The
/// subtype must be non-empty printable ASCII without spaces (ID3v2 stores the
/// type as NUL-terminated Latin-1).
bool _coverMimeAllowed(String mimeType) {
  if (mimeType == 'application/octet-stream') return true;
  if (!mimeType.startsWith('image/')) return false;
  final subtype = mimeType.substring('image/'.length);
  return subtype.isNotEmpty &&
      subtype.codeUnits.every((unit) => unit > 0x20 && unit < 0x7f);
}

/// The UTF-8 JSON request of a tag write: [tags] written as given, and the
/// cover set to [cover], removed ([removeCover]) or kept (neither). [format]
/// is the container hint (null: detect). Not exported.
///
/// Throws [ArgumentError] when a value is out of range, a string contains
/// U+0000, the cover is empty or its MIME type is neither `image/...` nor
/// `application/octet-stream`, or both [cover] and [removeCover] are given.
/// Empty and whitespace-only strings are sent as null.
Uint8List tagsRequestJson(
  AudioTags tags, {
  AudioCover? cover,
  bool removeCover = false,
  AudioContainer? format,
}) {
  if (cover != null && removeCover) {
    throw ArgumentError('Pass cover or removeCover: true, not both');
  }
  if (cover != null) {
    if (cover.data.isEmpty) {
      throw ArgumentError.value(cover, 'cover', 'has no image data');
    }
    if (!_coverMimeAllowed(cover.mimeType)) {
      throw ArgumentError.value(
        cover.mimeType,
        'cover.mimeType',
        'must be an image/ type or application/octet-stream',
      );
    }
  }
  String? text(String? value, String name) {
    if (value == null || value.trim().isEmpty) return null;
    if (value.contains('\u0000')) {
      throw ArgumentError.value(value, name, 'must not contain U+0000');
    }
    return value;
  }

  int? number(int? value, String name, int max) {
    if (value != null && (value < 1 || value > max)) {
      throw ArgumentError.value(value, name, 'must be in 1..$max');
    }
    return value;
  }

  final request = {
    'tags': {
      'title': text(tags.title, 'title'),
      'artist': text(tags.artist, 'artist'),
      'album': text(tags.album, 'album'),
      'albumArtist': text(tags.albumArtist, 'albumArtist'),
      'genre': text(tags.genre, 'genre'),
      'comment': text(tags.comment, 'comment'),
      'year': number(tags.year, 'year', 9999),
      'track': number(tags.track, 'track', 65535),
      'trackTotal': number(tags.trackTotal, 'trackTotal', 65535),
      'disc': number(tags.disc, 'disc', 65535),
      'discTotal': number(tags.discTotal, 'discTotal', 65535),
    },
    'cover': cover != null
        ? 'set'
        : removeCover
        ? 'remove'
        : 'keep',
    // MIME and image bytes go with "set" only.
    'coverMime': cover?.mimeType,
    'format': format?.wireValue,
  };
  return utf8.encode(jsonEncode(request));
}
