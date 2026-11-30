//! Tag writing: the 11 fields of `TagFields` and the front cover, with `lofty` (CAF: the `info`
//! chunk, in `caf_tags.rs`).

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::io::FileLike;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, Tag, TagType};
use serde::Deserialize;

use crate::error::FrustbiteErrorCode as Code;
use crate::probe::FrustbiteContainer;
use crate::tags::{TagFields, parse_tagged};

/// What a write does with the pictures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CoverAction {
    /// Pictures stay as they are.
    Keep,
    /// Replaces the front cover (in a tag without one, the first picture, which reading
    /// reports as the cover); other pictures stay.
    Set { mime: String, data: Vec<u8> },
    /// Removes every picture.
    Remove,
}

/// A parsed and validated tag write request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TagRequest {
    /// Written exactly: `None` removes the field. Strings are trimmed and non-empty.
    pub(crate) tags: TagFields,
    pub(crate) cover: CoverAction,
    /// Container hint, as for `frustbite_open_memory`; `None` detects it.
    pub(crate) format: Option<FrustbiteContainer>,
}

/// Cover MIME types a request may set.
const COVER_MIMES: [&str; 4] = ["image/jpeg", "image/png", "image/gif", "image/bmp"];

/// Formats frustbite writes tags to with lofty (CAF is handled apart).
const LOFTY_FORMATS: [FileType; 7] = [
    FileType::Mpeg,
    FileType::Mp4,
    FileType::Aac,
    FileType::Flac,
    FileType::Opus,
    FileType::Vorbis,
    FileType::Wav,
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RawRequest {
    tags: RawTags,
    #[serde(default)]
    cover: RawCover,
    cover_mime: Option<String>,
    format: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RawTags {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    album_artist: Option<String>,
    genre: Option<String>,
    comment: Option<String>,
    year: Option<u32>,
    track: Option<u32>,
    track_total: Option<u32>,
    disc: Option<u32>,
    disc_total: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum RawCover {
    #[default]
    Keep,
    Set,
    Remove,
}

/// A string containing NUL is invalid; a blank one is `None`; others are trimmed.
fn text(value: Option<String>) -> Result<Option<String>, Code> {
    match value {
        Some(value) if value.contains('\0') => Err(Code::InvalidParameter),
        Some(value) => {
            let value = value.trim();
            Ok((!value.is_empty()).then(|| value.to_owned()))
        }
        None => Ok(None),
    }
}

/// A number outside `1..=max` is invalid.
fn number(value: Option<u32>, max: u32) -> Result<Option<u32>, Code> {
    match value {
        Some(n) if !(1..=max).contains(&n) => Err(Code::InvalidParameter),
        value => Ok(value),
    }
}

/// Parses the request JSON (`{"tags": {...}, "cover": "keep"|"set"|"remove", "coverMime",
/// "format"}`; unknown keys rejected, missing ones null) with `cover` holding the image bytes
/// for `"set"` and nothing otherwise. Any rule broken is an `InvalidParameter`.
pub(crate) fn parse_request(json: &[u8], cover: &[u8]) -> Result<TagRequest, Code> {
    let raw: RawRequest = serde_json::from_slice(json).map_err(|_| Code::InvalidParameter)?;
    let tags = raw.tags;
    let tags = TagFields {
        title: text(tags.title)?,
        artist: text(tags.artist)?,
        album: text(tags.album)?,
        album_artist: text(tags.album_artist)?,
        genre: text(tags.genre)?,
        comment: text(tags.comment)?,
        year: number(tags.year, 9999)?,
        track: number(tags.track, 65_535)?,
        track_total: number(tags.track_total, 65_535)?,
        disc: number(tags.disc, 65_535)?,
        disc_total: number(tags.disc_total, 65_535)?,
    };
    let cover = match (raw.cover, raw.cover_mime) {
        (RawCover::Set, Some(mime))
            if COVER_MIMES.contains(&mime.as_str()) && !cover.is_empty() =>
        {
            CoverAction::Set {
                mime,
                data: cover.to_vec(),
            }
        }
        (RawCover::Keep, None) if cover.is_empty() => CoverAction::Keep,
        (RawCover::Remove, None) if cover.is_empty() => CoverAction::Remove,
        _ => return Err(Code::InvalidParameter),
    };
    let format = match raw.format {
        Some(value) => FrustbiteContainer::from_hint(value)?,
        None => None,
    };
    Ok(TagRequest {
        tags,
        cover,
        format,
    })
}

/// Replaces the text items under `key` with `value`.
fn set_text(tag: &mut Tag, key: ItemKey, value: Option<&String>) {
    tag.remove_key(key);
    if let Some(value) = value {
        tag.insert_text(key, value.clone());
    }
}

/// Writes the 11 fields into `tag`. A field the tag type cannot hold is skipped by lofty.
fn apply_fields(tag: &mut Tag, fields: &TagFields) {
    let texts = [
        (ItemKey::TrackTitle, &fields.title),
        (ItemKey::TrackArtist, &fields.artist),
        (ItemKey::AlbumTitle, &fields.album),
        (ItemKey::AlbumArtist, &fields.album_artist),
        (ItemKey::Genre, &fields.genre),
        (ItemKey::Comment, &fields.comment),
    ];
    for (key, value) in texts {
        set_text(tag, key, value.as_ref());
    }
    let numbers = [
        (ItemKey::TrackNumber, fields.track),
        (ItemKey::TrackTotal, fields.track_total),
        (ItemKey::DiscNumber, fields.disc),
        (ItemKey::DiscTotal, fields.disc_total),
    ];
    for (key, value) in numbers {
        set_text(tag, key, value.map(|n| n.to_string()).as_ref());
    }
    // `Tag::date` (what reading uses) reads `RecordingDate`, then `Year`; `set_date` writes the
    // first and removes the second. ID3v1 takes its year from either.
    tag.remove_date();
    if let Some(year) = fields.year.and_then(|year| u16::try_from(year).ok()) {
        tag.set_date(Timestamp {
            year,
            ..Timestamp::default()
        });
    }
}

/// Applies the cover action to a tag that holds pictures. The new cover takes the place of the
/// first front cover, or of the first picture (MP4 pictures have no type: lofty reads them all
/// as `Other`), so reading reports it; further front covers go.
fn apply_cover(tag: &mut Tag, cover: &CoverAction) {
    if !matches!(
        tag.tag_type(),
        TagType::Id3v2 | TagType::Mp4Ilst | TagType::VorbisComments | TagType::Ape
    ) {
        return;
    }
    match cover {
        CoverAction::Keep => {}
        CoverAction::Remove => {
            while !tag.pictures().is_empty() {
                tag.remove_picture(0);
            }
        }
        CoverAction::Set { mime, data } => {
            let is_front = |picture: &Picture| picture.pic_type() == PictureType::CoverFront;
            let index = tag.pictures().iter().position(is_front).unwrap_or(0);
            // From the end, so `index` (the first front cover) stays where it is.
            for i in (index + 1..tag.pictures().len()).rev() {
                if is_front(&tag.pictures()[i]) {
                    tag.remove_picture(i);
                }
            }
            let picture = Picture::unchecked(data.clone())
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::from_str(mime))
                .build();
            tag.set_picture(index, picture);
        }
    }
}

/// Rewrites the tags of `file` in place with lofty: every tag present gets the request, the
/// format's primary tag (and for WAV also RIFF `INFO`) is created when missing.
fn write_lofty<F: FileLike>(file: &mut F, request: &TagRequest) -> Result<(), Code> {
    let mut tagged = parse_tagged(&mut *file, request.format)?;
    let file_type = tagged.file_type();
    if !LOFTY_FORMATS.contains(&file_type) {
        return Err(Code::UnsupportedFormat);
    }
    let mut wanted = vec![tagged.primary_tag_type()];
    if file_type == FileType::Wav {
        wanted.push(TagType::RiffInfo);
    }
    for tag_type in wanted {
        if tagged.tag(tag_type).is_none() {
            tagged.insert_tag(Tag::new(tag_type));
        }
    }
    let types: Vec<TagType> = tagged.tags().iter().map(Tag::tag_type).collect();
    for tag_type in types {
        if let Some(tag) = tagged.tag_mut(tag_type) {
            apply_fields(tag, &request.tags);
            apply_cover(tag, &request.cover);
        }
    }
    // A lofty panic here (a hostile file that parsed) counts as unparsable input.
    catch_unwind(AssertUnwindSafe(|| {
        tagged
            .save_to(file, WriteOptions::default())
            .map_err(|_| Code::EncodingError)
    }))
    .unwrap_or(Err(Code::DecodingError))
}

/// How many leading bytes lofty guesses a format from.
const HEAD_LEN: usize = 36;

/// Who writes the tags of a file starting with `head`.
enum Writer {
    Caf,
    Lofty,
}

/// CAF by its magic. lofty only when the leading bytes name the format (a magic, an MPEG or
/// ADTS frame sync, an ID3v2 tag) or the hint says MP3 or ADTS: otherwise lofty searches the
/// data for a frame sync and would tag WebM or random bytes as MP3.
fn writer(head: &[u8], hint: Option<FrustbiteContainer>) -> Result<Writer, Code> {
    if head.starts_with(b"caff") {
        Ok(Writer::Caf)
    } else if FileType::from_buffer(head).is_some()
        || head.starts_with(b"ID3")
        || matches!(
            hint,
            Some(FrustbiteContainer::Mp3 | FrustbiteContainer::Adts)
        )
    {
        Ok(Writer::Lofty)
    } else {
        Err(Code::UnsupportedFormat)
    }
}

#[cfg(feature = "opus")]
fn write_caf(bytes: &[u8], request: &TagRequest) -> Result<Vec<u8>, Code> {
    crate::caf_tags::write_caf_tags(bytes, &request.tags)
}

/// Without the `opus` feature frustbite reads no CAF.
#[cfg(not(feature = "opus"))]
fn write_caf(_: &[u8], _: &TagRequest) -> Result<Vec<u8>, Code> {
    Err(Code::UnsupportedFormat)
}

/// `input` with the request's tags and cover written. The cover is skipped for CAF.
pub(crate) fn write_tags_to_bytes(input: &[u8], request: &TagRequest) -> Result<Vec<u8>, Code> {
    match writer(&input[..input.len().min(HEAD_LEN)], request.format)? {
        Writer::Caf => write_caf(input, request),
        Writer::Lofty => {
            let mut cursor = Cursor::new(input.to_vec());
            write_lofty(&mut cursor, request)?;
            Ok(cursor.into_inner())
        }
    }
}

/// Writes the request's tags and cover into `file` (open for reading and writing) in place.
/// On an error the file may be partly written. A CAF is read whole, rewritten and truncated.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_tags_in_file(
    file: &mut std::fs::File,
    request: &TagRequest,
) -> Result<(), Code> {
    use std::io::{Read, Seek, Write};
    let mut head = Vec::with_capacity(HEAD_LEN);
    file.rewind()
        .and_then(|_| {
            Read::by_ref(file)
                .take(HEAD_LEN as u64)
                .read_to_end(&mut head)
        })
        .and_then(|_| file.rewind())
        .map_err(|_| Code::IoError)?;
    match writer(&head, request.format)? {
        Writer::Caf => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|_| Code::IoError)?;
            let out = write_caf(&bytes, request)?;
            file.rewind()
                .and_then(|_| file.write_all(&out))
                .and_then(|_| file.set_len(out.len() as u64))
                .map_err(|_| Code::IoError)
        }
        Writer::Lofty => write_lofty(file, request),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use lofty::file::TaggedFile;
    use serde_json::{Value, json};

    use crate::decode::Decoded;
    use crate::encode::{OpusApplication, OpusContainer, OpusSettings, Output};
    use crate::probe::FrustbiteAudio;
    use crate::wav::FrustbiteWavFormat;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../packages/frustbite/test/fixtures/"
    );

    /// A 1x1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xC9, 0xFE, 0x92, 0xEF, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    /// A JFIF header and end marker: enough for a picture frame.
    const JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9,
    ];

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{FIXTURES}{name}")).unwrap()
    }

    /// The fixtures every format test runs on, as far as this build decodes them.
    fn every_format() -> Vec<&'static str> {
        let mut names = Vec::new();
        if cfg!(feature = "mp3") {
            names.push("tone.mp3");
        }
        if cfg!(feature = "aac") {
            names.extend(["tone.m4a", "tone.aac"]);
        }
        if cfg!(feature = "flac") {
            names.push("tone.flac");
        }
        if cfg!(feature = "vorbis") {
            names.push("tone.ogg");
        }
        if cfg!(feature = "opus") {
            names.extend(["tone.opus", "tone_apple.caf"]);
        }
        names.extend(["tone.wav", "notags.wav"]);
        names
    }

    /// All 11 fields: Cyrillic and emoji, a 2 000-character comment.
    fn full() -> TagFields {
        TagFields {
            title: Some("Голосовое 1 🎙".to_owned()),
            artist: Some("Исполнитель".to_owned()),
            album: Some("Альбом 💿".to_owned()),
            album_artist: Some("Various".to_owned()),
            genre: Some("Speech".to_owned()),
            comment: Some("ж🎧".repeat(1000)),
            year: Some(2026),
            track: Some(3),
            track_total: Some(12),
            disc: Some(1),
            disc_total: Some(2),
        }
    }

    fn title(title: &str) -> TagFields {
        TagFields {
            title: Some(title.to_owned()),
            ..TagFields::default()
        }
    }

    fn request(tags: TagFields, cover: CoverAction) -> TagRequest {
        TagRequest {
            tags,
            cover,
            format: None,
        }
    }

    fn set_cover(mime: &str, data: &[u8]) -> CoverAction {
        CoverAction::Set {
            mime: mime.to_owned(),
            data: data.to_vec(),
        }
    }

    fn write(bytes: &[u8], request: &TagRequest, name: &str) -> Vec<u8> {
        write_tags_to_bytes(bytes, request).unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    /// The tags JSON and the cover (MIME, bytes) frustbite reads from `bytes`.
    fn read_back(bytes: &[u8]) -> (Value, Option<(String, Vec<u8>)>) {
        let audio = FrustbiteAudio::open_memory(bytes, None).unwrap();
        let data = audio.tag_data().unwrap();
        let cover = data
            .cover
            .as_ref()
            .map(|c| (c.mime.clone(), c.data.clone()));
        (serde_json::from_slice(&data.json).unwrap(), cover)
    }

    /// As `read_back`, for files frustbite cannot open (a FLAC without audio frames).
    fn read_tags_only(bytes: &[u8]) -> (Value, Option<(String, Vec<u8>)>) {
        let data = crate::tags::read_from(Cursor::new(bytes), None);
        let cover = data.cover.map(|c| (c.mime, c.data));
        (serde_json::from_slice(&data.json).unwrap(), cover)
    }

    fn json_of(fields: &TagFields) -> Value {
        serde_json::to_value(fields).unwrap()
    }

    fn decode(bytes: &[u8]) -> Decoded {
        FrustbiteAudio::open_memory(bytes, None)
            .unwrap()
            .decode()
            .unwrap()
    }

    fn lofty(bytes: &[u8]) -> TaggedFile {
        crate::tags::parse_tagged(Cursor::new(bytes), None).unwrap()
    }

    #[test]
    fn write_round_trip_every_format() {
        let request = request(full(), set_cover("image/png", PNG));
        for name in every_format() {
            let out = write(&fixture(name), &request, name);
            let (tags, cover) = read_back(&out);
            assert_eq!(tags, json_of(&full()), "{name}");
            let expected =
                (!name.ends_with(".caf")).then(|| ("image/png".to_owned(), PNG.to_vec()));
            assert_eq!(cover, expected, "{name}");
        }
    }

    #[test]
    fn write_keeps_audio() {
        let request = request(full(), set_cover("image/png", PNG));
        for name in every_format() {
            let input = fixture(name);
            let out = write(&input, &request, name);
            let (before, after) = (decode(&input), decode(&out));
            assert_eq!(after.sample_rate, before.sample_rate, "{name}");
            assert_eq!(after.channels, before.channels, "{name}");
            assert!(after.samples == before.samples, "{name}: samples differ");
        }
    }

    #[test]
    fn write_removes_null_fields() {
        let both = TagFields {
            artist: Some("a".to_owned()),
            ..title("t")
        };
        for name in every_format() {
            let once = write(
                &fixture(name),
                &request(both.clone(), CoverAction::Keep),
                name,
            );
            assert_eq!(read_back(&once).0, json_of(&both), "{name}");
            let twice = write(&once, &request(title("t"), CoverAction::Keep), name);
            let (tags, _) = read_back(&twice);
            assert_eq!(tags["artist"], Value::Null, "{name}");
            assert_eq!(tags, json_of(&title("t")), "{name}");
        }
    }

    #[cfg(feature = "mp3")]
    #[test]
    fn cover_keep_set_remove() {
        // A back cover next to the front one: `Set` replaces the front cover only.
        let mut tagged = lofty(&fixture("tone.mp3"));
        let back = Picture::unchecked(PNG.to_vec())
            .pic_type(PictureType::CoverBack)
            .mime_type(MimeType::Png)
            .build();
        tagged.tag_mut(TagType::Id3v2).unwrap().push_picture(back);
        let mut input = Cursor::new(fixture("tone.mp3"));
        tagged.save_to(&mut input, WriteOptions::default()).unwrap();
        let input = write(
            &input.into_inner(),
            &request(full(), set_cover("image/png", PNG)),
            "set png",
        );
        assert_eq!(
            read_back(&input).1,
            Some(("image/png".to_owned(), PNG.to_vec()))
        );

        let kept = write(&input, &request(title("k"), CoverAction::Keep), "keep");
        assert_eq!(
            read_back(&kept).1,
            Some(("image/png".to_owned(), PNG.to_vec()))
        );

        let jpeg = write(
            &input,
            &request(full(), set_cover("image/jpeg", JPEG)),
            "jpeg",
        );
        assert_eq!(
            read_back(&jpeg).1,
            Some(("image/jpeg".to_owned(), JPEG.to_vec()))
        );
        let pictures = lofty(&jpeg)
            .tag(TagType::Id3v2)
            .unwrap()
            .pictures()
            .to_vec();
        let types: Vec<_> = pictures.iter().map(Picture::pic_type).collect();
        assert_eq!(types.len(), 2, "{types:?}");
        assert!(types.contains(&PictureType::CoverBack), "{types:?}");
        assert!(types.contains(&PictureType::CoverFront), "{types:?}");

        let removed = write(&input, &request(full(), CoverAction::Remove), "remove");
        assert_eq!(read_back(&removed).1, None);
        let tags = lofty(&removed);
        assert!(tags.tags().iter().all(|tag| tag.pictures().is_empty()));
    }

    #[cfg(all(feature = "mp3", feature = "flac"))]
    #[test]
    fn write_keeps_unmanaged_items() {
        use lofty::config::ParseOptions;
        let with_item = |name: &str, tag_type: TagType, key: ItemKey, value: &str| {
            let mut tagged = lofty(&fixture(name));
            let tag = tagged.tag_mut(tag_type).unwrap();
            assert!(tag.insert_text(key, value.to_owned()), "{name}");
            let mut out = Cursor::new(fixture(name));
            tagged.save_to(&mut out, WriteOptions::default()).unwrap();
            out.into_inner()
        };
        let request = request(full(), set_cover("image/png", PNG));

        let mp3 = with_item(
            "tone.mp3",
            TagType::Id3v2,
            ItemKey::UnsyncLyrics,
            "la la la",
        );
        let lyrics = |bytes: &[u8]| {
            let file =
                lofty::mpeg::MpegFile::read_from(&mut Cursor::new(bytes), ParseOptions::new())
                    .unwrap();
            let tag = file.id3v2().unwrap();
            tag.unsync_text()
                .map(|frame| frame.content.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(lyrics(&mp3), ["la la la"], "precondition");
        assert_eq!(lyrics(&write(&mp3, &request, "mp3")), ["la la la"]);

        let flac = with_item(
            "tone.flac",
            TagType::VorbisComments,
            ItemKey::ReplayGainTrackGain,
            "-6.50 dB",
        );
        let gain = |bytes: &[u8]| {
            let file =
                lofty::flac::FlacFile::read_from(&mut Cursor::new(bytes), ParseOptions::new())
                    .unwrap();
            let comments = file.vorbis_comments().unwrap();
            comments.get("REPLAYGAIN_TRACK_GAIN").map(str::to_owned)
        };
        assert_eq!(gain(&flac).as_deref(), Some("-6.50 dB"), "precondition");
        assert_eq!(
            gain(&write(&flac, &request, "flac")).as_deref(),
            Some("-6.50 dB")
        );
    }

    #[cfg(feature = "mp3")]
    #[test]
    fn write_updates_secondary_tags() {
        let input = fixture("id3v1_cp1251.mp3");
        assert!(lofty(&input).tag(TagType::Id3v1).is_some(), "precondition");
        let out = write(&input, &request(title("New"), CoverAction::Keep), "id3v1");
        let tagged = lofty(&out);
        for tag_type in [TagType::Id3v2, TagType::Id3v1] {
            let tag = tagged
                .tag(tag_type)
                .unwrap_or_else(|| panic!("{tag_type:?}"));
            assert_eq!(tag.title().as_deref(), Some("New"), "{tag_type:?}");
        }
        assert_eq!(read_back(&out).0["title"], "New");
    }

    #[test]
    fn wav_gets_both_tags() {
        let input = fixture("notags.wav");
        assert!(lofty(&input).tags().is_empty(), "precondition");
        let out = write(&input, &request(full(), set_cover("image/png", PNG)), "wav");
        let tagged = lofty(&out);
        for tag_type in [TagType::Id3v2, TagType::RiffInfo] {
            let tag = tagged
                .tag(tag_type)
                .unwrap_or_else(|| panic!("{tag_type:?}"));
            assert_eq!(tag.title(), full().title.map(Into::into), "{tag_type:?}");
        }
        assert_eq!(read_back(&out).0, json_of(&full()));
    }

    #[test]
    fn write_twice_is_stable() {
        let request = request(full(), set_cover("image/png", PNG));
        for name in every_format() {
            let once = write(&fixture(name), &request, name);
            let twice = write(&once, &request, name);
            assert_eq!(read_back(&twice), read_back(&once), "{name}");
            assert!(
                twice.len() <= once.len() + 4096,
                "{name}: {} -> {}",
                once.len(),
                twice.len()
            );
        }
    }

    #[test]
    fn encoded_outputs_take_tags() {
        let tone = |frames: usize| Decoded {
            samples: (0..frames)
                .map(|i| (i as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU).sin() * 0.5)
                .collect(),
            sample_rate: 48_000,
            channels: 1,
        };
        let opus = |container| {
            Output::Opus(OpusSettings {
                application: OpusApplication::Audio,
                channels: None,
                bitrate: 32_000,
                container,
                complexity: 10,
                vbr: true,
            })
        };
        let mut outputs = vec![("wav", Output::Wav(FrustbiteWavFormat::Pcm16))];
        if cfg!(feature = "flac") {
            outputs.push(("flac", Output::Flac { level: 5, bits: 16 }));
        }
        if cfg!(feature = "opus") {
            outputs.push(("ogg", opus(OpusContainer::Ogg)));
            outputs.push(("caf", opus(OpusContainer::Caf)));
        }
        let request = request(full(), set_cover("image/png", PNG));
        for (name, output) in outputs {
            for frames in [48_000, 0] {
                let encoded = crate::encode::encode(tone(frames), &output).unwrap();
                let out = write(&encoded, &request, name);
                let opens = |bytes: &[u8]| FrustbiteAudio::open_memory(bytes, None).is_ok();
                assert_eq!(opens(&out), opens(&encoded), "{name} {frames}");
                let (tags, cover) = if frames == 0 {
                    read_tags_only(&out)
                } else {
                    read_back(&out)
                };
                assert_eq!(tags, json_of(&full()), "{name} {frames}");
                let expected = (name != "caf").then(|| ("image/png".to_owned(), PNG.to_vec()));
                assert_eq!(cover, expected, "{name} {frames}");
            }
        }
    }

    #[test]
    fn unsupported_and_broken_inputs() {
        let request = request(full(), set_cover("image/png", PNG));
        assert_eq!(
            write_tags_to_bytes(&fixture("tone.webm"), &request).err(),
            Some(Code::UnsupportedFormat)
        );
        let corrupt = write_tags_to_bytes(&fixture("corrupt.bin"), &request).err();
        assert!(
            matches!(corrupt, Some(Code::UnsupportedFormat | Code::DecodingError)),
            "{corrupt:?}"
        );
        assert_eq!(
            write_tags_to_bytes(&[], &request).err(),
            Some(Code::UnsupportedFormat)
        );
        for name in ["tone.mp3", "tone.m4a", "tone.flac", "tone.ogg", "tone.wav"] {
            let bytes = fixture(name);
            for len in (0..bytes.len()).step_by(97) {
                // Either result is fine; a panic is not.
                let _ = write_tags_to_bytes(&bytes[..len], &request);
            }
        }
    }

    #[cfg(not(feature = "opus"))]
    #[test]
    fn caf_without_opus_is_unsupported() {
        let request = request(full(), CoverAction::Keep);
        assert_eq!(
            write_tags_to_bytes(&fixture("tone_apple.caf"), &request),
            Err(Code::UnsupportedFormat)
        );
    }

    fn full_json() -> Value {
        json!({
            "tags": {
                "title": "Голосовое 1 🎙",
                "artist": "Исполнитель",
                "album": "Альбом 💿",
                "albumArtist": "Various",
                "genre": "Speech",
                "comment": "ж🎧".repeat(1000),
                "year": 2026,
                "track": 3,
                "trackTotal": 12,
                "disc": 1,
                "discTotal": 2,
            },
            "cover": "set",
            "coverMime": "image/png",
            "format": null,
        })
    }

    fn parse(json: &Value, cover: &[u8]) -> Result<TagRequest, Code> {
        parse_request(&serde_json::to_vec(json).unwrap(), cover)
    }

    #[test]
    fn parse_request_rules() {
        assert_eq!(
            parse(&full_json(), PNG),
            Ok(request(full(), set_cover("image/png", PNG)))
        );

        let mut keep = full_json();
        keep["tags"] = json!({ "title": "  padded  ", "artist": "  ", "album": "" });
        keep["cover"] = json!("keep");
        keep["coverMime"] = Value::Null;
        keep["format"] = json!(7);
        assert_eq!(
            parse(&keep, &[]),
            Ok(TagRequest {
                tags: title("padded"),
                cover: CoverAction::Keep,
                format: Some(FrustbiteContainer::Caf),
            })
        );
        let mut remove = keep.clone();
        remove["cover"] = json!("remove");
        remove["format"] = json!(u32::MAX);
        assert_eq!(
            parse(&remove, &[]).map(|r| (r.cover, r.format)),
            Ok((CoverAction::Remove, None))
        );
        // Every tag field and every other key may be left out.
        assert_eq!(
            parse(&json!({ "tags": {} }), &[]),
            Ok(request(TagFields::default(), CoverAction::Keep))
        );

        type Edit = (&'static str, fn(&mut Value));
        let edits: [Edit; 18] = [
            ("unknown key", |v| v["extra"] = json!(1)),
            ("unknown tag key", |v| v["tags"]["lyrics"] = json!("x")),
            ("no tags", |v| {
                v.as_object_mut().unwrap().remove("tags");
            }),
            ("year 0", |v| v["tags"]["year"] = json!(0)),
            ("year 10000", |v| v["tags"]["year"] = json!(10_000)),
            ("track 0", |v| v["tags"]["track"] = json!(0)),
            ("track 65536", |v| v["tags"]["track"] = json!(65_536)),
            ("trackTotal 0", |v| v["tags"]["trackTotal"] = json!(0)),
            ("disc 65536", |v| v["tags"]["disc"] = json!(65_536)),
            ("discTotal 0", |v| v["tags"]["discTotal"] = json!(0)),
            ("negative", |v| v["tags"]["year"] = json!(-1)),
            ("NUL", |v| v["tags"]["genre"] = json!("a\u{0}b")),
            ("webp", |v| v["coverMime"] = json!("image/webp")),
            ("set without MIME", |v| v["coverMime"] = Value::Null),
            ("bad cover action", |v| v["cover"] = json!("replace")),
            ("MIME without set", |v| v["cover"] = json!("keep")),
            ("bad format", |v| v["format"] = json!(8)),
            ("not a string", |v| v["tags"]["title"] = json!(1)),
        ];
        for (what, edit) in edits {
            let mut value = full_json();
            edit(&mut value);
            assert_eq!(parse(&value, PNG), Err(Code::InvalidParameter), "{what}");
        }
        assert_eq!(
            parse(&full_json(), &[]),
            Err(Code::InvalidParameter),
            "empty cover"
        );
        assert_eq!(
            parse(&keep, PNG),
            Err(Code::InvalidParameter),
            "bytes without set"
        );
        assert_eq!(
            parse_request(b"not json", &[]),
            Err(Code::InvalidParameter),
            "not json"
        );
    }

    #[test]
    fn write_in_file_changes_it_in_place() {
        use std::io::{Read, Seek, Write};
        let path =
            std::env::temp_dir().join(format!("frustbite_tag_write_{}.wav", std::process::id()));
        let input = fixture("tone.wav");
        std::fs::write(&path, &input).unwrap();
        let request = request(full(), set_cover("image/png", PNG));
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        write_tags_in_file(&mut file, &request).unwrap();
        file.rewind().unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        file.flush().unwrap();
        drop(file);
        std::fs::remove_file(&path).unwrap();
        // lofty orders ID3v2 frames through a `HashSet`, so the bytes differ from run to run.
        let in_memory = write_tags_to_bytes(&input, &request).unwrap();
        assert_eq!(bytes.len(), in_memory.len());
        assert_eq!(read_back(&bytes), read_back(&in_memory));
        assert_eq!(read_back(&bytes).0, json_of(&full()));
        assert!(decode(&bytes).samples == decode(&input).samples);
    }

    #[cfg(feature = "opus")]
    #[test]
    fn write_in_file_caf_shrinks_it() {
        use std::io::{Read, Seek};
        let path =
            std::env::temp_dir().join(format!("frustbite_tag_write_{}.caf", std::process::id()));
        let tagged = crate::caf_tags::tests::tagged_caf();
        std::fs::write(&path, &tagged).unwrap();
        // Removing every field drops the `info` chunk: the file gets shorter.
        let request = request(TagFields::default(), CoverAction::Remove);
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        write_tags_in_file(&mut file, &request).unwrap();
        file.rewind().unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        drop(file);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(bytes, crate::caf_tags::tests::our_caf());
    }
}
