//! Tags in a CAF `info` chunk: reading and writing.
//!
//! The `info` chunk is a u32 big-endian entry count, then NUL-terminated UTF-8 key and value
//! pairs. Apple reads only the first `info` chunk, so writing replaces it (or inserts one
//! before `data`, which keeps a `data` chunk of unknown size last) and drops any later ones.
//! Keys are compared case-sensitively, as Apple writes them. `title`, `artist`, `album`,
//! `genre`, `comments`, `year` and `track number` (`N` or `N/T`) are Apple's standard keys;
//! `album artist` and `disc number` are extra keys that Apple returns like any other. Keys
//! frustbite does not manage (`approximate duration in seconds`, `source bit depth`, ...) are
//! kept as they are, and so are the entries of a field written back unchanged.

use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::error::FrustbiteErrorCode as Code;
use crate::tags::{MAX_NUMBER, MAX_YEAR, TagFields, clean_number};

const TITLE: &[u8] = b"title";
const ARTIST: &[u8] = b"artist";
const ALBUM: &[u8] = b"album";
const ALBUM_ARTIST: &[u8] = b"album artist";
const GENRE: &[u8] = b"genre";
const COMMENTS: &[u8] = b"comments";
const YEAR: &[u8] = b"year";
const TRACK: &[u8] = b"track number";
const DISC: &[u8] = b"disc number";

/// The largest `info` body read or rewritten (lofty's default allocation limit): a bigger one
/// is no tag chunk anyone wrote.
const INFO_LIMIT: u64 = 16 * 1024 * 1024;

/// One `info` entry, as raw bytes so foreign keys and values are kept byte for byte.
type Entry = (Vec<u8>, Vec<u8>);

/// A chunk's type and offsets: `start` of its 12-byte header, `body` start and `end`.
#[derive(Debug, Clone, Copy)]
struct Chunk {
    kind: [u8; 4],
    start: u64,
    body: u64,
    end: u64,
}

/// Walks the chunks after the 8-byte file header. A `data` chunk of unknown size (-1), or one
/// that runs past the end of a file cut short, ends at the end of the file and ends the walk.
/// Any other chunk that does not fit, or bytes too few for a chunk header, is an error.
struct Chunks<R> {
    reader: R,
    at: u64,
    len: u64,
    done: bool,
}

/// Starts a walk over `reader`; not a CAF (no `caff` version 1 header) is a `DecodingError`.
fn chunks<R: Read + Seek>(mut reader: R) -> Result<Chunks<R>, Code> {
    let len = reader
        .seek(SeekFrom::End(0))
        .map_err(|_| Code::DecodingError)?;
    let mut header = [0u8; 8];
    reader
        .seek(SeekFrom::Start(0))
        .and_then(|_| reader.read_exact(&mut header))
        .map_err(|_| Code::DecodingError)?;
    if &header[..6] != b"caff\x00\x01" {
        return Err(Code::DecodingError);
    }
    Ok(Chunks {
        reader,
        at: 8,
        len,
        done: false,
    })
}

impl<R: Read + Seek> Chunks<R> {
    fn next_chunk(&mut self) -> Result<Chunk, Code> {
        let mut head = [0u8; 12];
        if self.len - self.at < 12 {
            return Err(Code::DecodingError);
        }
        self.reader
            .seek(SeekFrom::Start(self.at))
            .and_then(|_| self.reader.read_exact(&mut head))
            .map_err(|_| Code::DecodingError)?;
        let kind: [u8; 4] = head[..4].try_into().expect("4 bytes");
        let size = i64::from_be_bytes(head[4..].try_into().expect("8 bytes"));
        let body = self.at + 12;
        let room = self.len - body;
        let end = match u64::try_from(size) {
            Ok(size) if size <= room => body + size,
            _ if &kind == b"data" && (size == -1 || size > 0) => {
                self.done = true;
                self.len
            }
            _ => return Err(Code::DecodingError),
        };
        let chunk = Chunk {
            kind,
            start: self.at,
            body,
            end,
        };
        self.at = end;
        Ok(chunk)
    }

    /// Reads a chunk's body; `None` over `INFO_LIMIT`.
    fn body(&mut self, chunk: &Chunk) -> Option<Vec<u8>> {
        if chunk.end - chunk.body > INFO_LIMIT {
            return None;
        }
        let mut body = vec![0u8; usize::try_from(chunk.end - chunk.body).ok()?];
        self.reader.seek(SeekFrom::Start(chunk.body)).ok()?;
        self.reader.read_exact(&mut body).ok()?;
        Some(body)
    }
}

impl<R: Read + Seek> Iterator for Chunks<R> {
    type Item = Result<Chunk, Code>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.at >= self.len {
            return None;
        }
        let chunk = self.next_chunk();
        self.done |= chunk.is_err();
        Some(chunk)
    }
}

/// The entries of an `info` body. Lenient: it stops at the declared count or where the body
/// runs out.
fn parse_info(body: &[u8]) -> Vec<Entry> {
    let Some((count, rest)) = body.split_first_chunk::<4>() else {
        return Vec::new();
    };
    let count = u32::from_be_bytes(*count);
    let mut strings = rest.split(|&b| b == 0);
    (0..count)
        .map_while(|_| Some((strings.next()?.to_vec(), strings.next()?.to_vec())))
        .collect()
}

/// The first value stored under `key`.
fn value<'a>(entries: &'a [Entry], key: &[u8]) -> Option<&'a [u8]> {
    entries
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_slice())
}

/// A trimmed, non-empty text value.
fn text(entries: &[Entry], key: &[u8]) -> Option<String> {
    let value = String::from_utf8_lossy(value(entries, key)?);
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// The leading digits of `year` (Apple may store a full date), when in `1..=9999`.
fn year(entries: &[Entry]) -> Option<u32> {
    let value = String::from_utf8_lossy(value(entries, YEAR)?);
    let value = value.trim();
    let digits = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    clean_number(value[..digits].parse().ok(), MAX_YEAR)
}

/// `N` or `N/T`, with spaces allowed around each number; a part that is not a number in
/// `1..=65535` is `None`.
fn number_pair(entries: &[Entry], key: &[u8]) -> (Option<u32>, Option<u32>) {
    let Some(value) = value(entries, key) else {
        return (None, None);
    };
    let value = String::from_utf8_lossy(value);
    let (number, total) = value.split_once('/').unwrap_or((&value, ""));
    let positive = |part: &str| clean_number(part.trim().parse().ok(), MAX_NUMBER);
    (positive(number), positive(total))
}

fn fields(entries: &[Entry]) -> TagFields {
    let (track, track_total) = number_pair(entries, TRACK);
    let (disc, disc_total) = number_pair(entries, DISC);
    TagFields {
        title: text(entries, TITLE),
        artist: text(entries, ARTIST),
        album: text(entries, ALBUM),
        album_artist: text(entries, ALBUM_ARTIST),
        genre: text(entries, GENRE),
        comment: text(entries, COMMENTS),
        year: year(entries),
        track,
        track_total,
        disc,
        disc_total,
    }
}

/// Tags from the first `info` chunk; `None` when the source is not a CAF or has no `info`
/// chunk before the walk stops (the end, or a malformed chunk).
pub(crate) fn read_caf_tags<R: Read + Seek>(reader: R) -> Option<TagFields> {
    let mut chunks = chunks(reader).ok()?;
    let info = chunks
        .by_ref()
        .map_while(Result::ok)
        .find(|chunk| &chunk.kind == b"info")?;
    Some(fields(&parse_info(&chunks.body(&info)?)))
}

/// `N`, `N/T`, `0/T` for a total without its number (read back as no number), or nothing.
fn format_pair(number: Option<u32>, total: Option<u32>) -> Option<String> {
    match (number, total) {
        (Some(number), Some(total)) => Some(format!("{number}/{total}")),
        (Some(number), None) => Some(number.to_string()),
        (None, Some(total)) => Some(format!("0/{total}")),
        (None, None) => None,
    }
}

/// `old` with `tags` written: a field whose value is what reading reports from `old` keeps its
/// entries as they are (a full date, a second value); the entries of a changed field are
/// dropped and its new value appended. A value containing NUL cannot be stored and is an
/// `InvalidParameter`.
fn merged(old: Vec<Entry>, tags: &TagFields) -> Result<Vec<Entry>, Code> {
    let now = fields(&old);
    let ours = [
        (TITLE, tags.title.clone(), tags.title == now.title),
        (ARTIST, tags.artist.clone(), tags.artist == now.artist),
        (ALBUM, tags.album.clone(), tags.album == now.album),
        (
            ALBUM_ARTIST,
            tags.album_artist.clone(),
            tags.album_artist == now.album_artist,
        ),
        (GENRE, tags.genre.clone(), tags.genre == now.genre),
        (COMMENTS, tags.comment.clone(), tags.comment == now.comment),
        (
            YEAR,
            tags.year.map(|year| year.to_string()),
            tags.year == now.year,
        ),
        (
            TRACK,
            format_pair(tags.track, tags.track_total),
            (tags.track, tags.track_total) == (now.track, now.track_total),
        ),
        (
            DISC,
            format_pair(tags.disc, tags.disc_total),
            (tags.disc, tags.disc_total) == (now.disc, now.disc_total),
        ),
    ];
    let changed: Vec<&[u8]> = ours
        .iter()
        .filter(|(_, _, same)| !same)
        .map(|(key, _, _)| *key)
        .collect();
    let mut entries: Vec<Entry> = old
        .into_iter()
        .filter(|(key, _)| !changed.contains(&key.as_slice()))
        .collect();
    for (key, value, same) in ours {
        let Some(value) = value else { continue };
        if value.contains('\0') {
            return Err(Code::InvalidParameter);
        }
        if !same {
            entries.push((key.to_vec(), value.into_bytes()));
        }
    }
    Ok(entries)
}

fn info_chunk(entries: &[Entry]) -> Vec<u8> {
    let mut body = (entries.len() as u32).to_be_bytes().to_vec();
    for (key, value) in entries {
        body.extend(key);
        body.push(0);
        body.extend(value);
        body.push(0);
    }
    let mut chunk = b"info".to_vec();
    chunk.extend((body.len() as u64).to_be_bytes());
    chunk.extend(body);
    chunk
}

/// Returns `bytes` with `tags` in one `info` chunk, in place of the first existing one or
/// before `data`; later `info` chunks are dropped, and with no entries left there is none.
/// Not a CAF, or a malformed chunk list (no `desc` first, no `data`, a chunk that does not
/// fit), or an `info` chunk over 16 MB, is a `DecodingError`.
pub(crate) fn write_caf_tags(bytes: &[u8], tags: &TagFields) -> Result<Vec<u8>, Code> {
    let list = chunks(Cursor::new(bytes))?.collect::<Result<Vec<_>, _>>()?;
    let has = |kind: &[u8; 4]| list.iter().any(|chunk| &chunk.kind == kind);
    if list.first().map(|chunk| &chunk.kind) != Some(b"desc") || !has(b"data") {
        return Err(Code::DecodingError);
    }
    // Offsets are within `bytes`, so they fit in `usize`.
    let range = |from: u64, to: u64| &bytes[from as usize..to as usize];
    let info = list.iter().find(|chunk| &chunk.kind == b"info");
    if info.is_some_and(|chunk| chunk.end - chunk.body > INFO_LIMIT) {
        return Err(Code::DecodingError);
    }
    let old = info
        .map(|chunk| parse_info(range(chunk.body, chunk.end)))
        .unwrap_or_default();
    let entries = merged(old, tags)?;
    let mut info = (!entries.is_empty()).then(|| info_chunk(&entries));

    let mut out = Vec::with_capacity(bytes.len() + info.as_ref().map_or(0, Vec::len));
    out.extend(&bytes[..8]);
    for chunk in &list {
        // The new chunk goes where the first `info` or `data` chunk is.
        if matches!(&chunk.kind, b"info" | b"data")
            && let Some(info) = info.take()
        {
            out.extend(info);
        }
        if &chunk.kind != b"info" {
            out.extend(range(chunk.start, chunk.end));
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    use crate::decode::Decoded;
    use crate::encode::{OpusApplication, OpusContainer, OpusSettings, Output};
    use crate::error::FrustbiteErrorCode as Code;
    use crate::probe::FrustbiteAudio;
    use crate::tags::TagFields;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../packages/frustbite/test/fixtures/"
    );

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{FIXTURES}{name}")).unwrap()
    }

    /// A 1 s mono 440 Hz tone encoded by frustbite as Opus in CAF (no `info` chunk).
    pub(crate) fn our_caf() -> Vec<u8> {
        let samples = (0..48_000)
            .map(|i| (i as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU).sin() * 0.5)
            .collect();
        let pcm = Decoded {
            samples,
            sample_rate: 48_000,
            channels: 1,
        };
        let output = Output::Opus(OpusSettings {
            application: OpusApplication::Audio,
            channels: Some(1),
            bitrate: 32_000,
            container: OpusContainer::Caf,
            complexity: 10,
            vbr: true,
        });
        crate::encode::encode(pcm, &output).unwrap()
    }

    /// All 11 fields set.
    pub(crate) fn full_fields() -> TagFields {
        TagFields {
            title: Some("Голосовое 1 🎙".to_owned()),
            artist: Some("frustbite".to_owned()),
            album: Some("Voice notes".to_owned()),
            album_artist: Some("Various".to_owned()),
            genre: Some("Speech".to_owned()),
            comment: Some("recorded on a phone".to_owned()),
            year: Some(2026),
            track: Some(3),
            track_total: Some(12),
            disc: Some(1),
            disc_total: Some(2),
        }
    }

    /// `our_caf()` with `full_fields()` written.
    pub(crate) fn tagged_caf() -> Vec<u8> {
        write_caf_tags(&our_caf(), &full_fields()).unwrap()
    }

    fn read(bytes: &[u8]) -> Option<TagFields> {
        read_caf_tags(Cursor::new(bytes))
    }

    /// `(type, declared size, body)` of each chunk; a `data` chunk of size -1 runs to the end.
    fn chunks(bytes: &[u8]) -> Vec<([u8; 4], i64, &[u8])> {
        let mut out = Vec::new();
        let mut at = 8;
        while at < bytes.len() {
            let kind: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
            let size = i64::from_be_bytes(bytes[at + 4..at + 12].try_into().unwrap());
            let end = if size == -1 {
                bytes.len()
            } else {
                at + 12 + usize::try_from(size).unwrap()
            };
            out.push((kind, size, &bytes[at + 12..end]));
            at = end;
        }
        assert_eq!(at, bytes.len());
        out
    }

    fn kinds(bytes: &[u8]) -> Vec<[u8; 4]> {
        chunks(bytes).iter().map(|(kind, _, _)| *kind).collect()
    }

    fn info_bodies(bytes: &[u8]) -> Vec<&[u8]> {
        chunks(bytes)
            .into_iter()
            .filter(|(kind, _, _)| kind == b"info")
            .map(|(_, _, body)| body)
            .collect()
    }

    /// The `(key, value)` pairs of the only `info` chunk.
    fn entries(bytes: &[u8]) -> Vec<(String, String)> {
        let bodies = info_bodies(bytes);
        assert_eq!(bodies.len(), 1);
        let body = bodies[0];
        let count = u32::from_be_bytes(body[..4].try_into().unwrap()) as usize;
        let strings: Vec<String> = body[4..]
            .split(|&b| b == 0)
            .map(|s| String::from_utf8(s.to_vec()).unwrap())
            .collect();
        // Every string is NUL-terminated, so the split ends with one empty piece.
        assert_eq!(strings.len(), count * 2 + 1);
        assert_eq!(strings.last().map(String::as_str), Some(""));
        strings[..count * 2]
            .chunks(2)
            .map(|pair| (pair[0].clone(), pair[1].clone()))
            .collect()
    }

    fn entry(bytes: &[u8], key: &str) -> Option<String> {
        entries(bytes)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// `our_caf()` with a hand-made `info` chunk holding `pairs` inserted before `data`.
    pub(crate) fn caf_with_info(pairs: &[(&str, &str)]) -> Vec<u8> {
        let plain = our_caf();
        let data = plain.windows(4).position(|w| w == b"data").unwrap();
        let mut body = (pairs.len() as u32).to_be_bytes().to_vec();
        for (key, value) in pairs {
            body.extend(key.as_bytes());
            body.push(0);
            body.extend(value.as_bytes());
            body.push(0);
        }
        let mut out = plain[..data].to_vec();
        out.extend(b"info");
        out.extend((body.len() as i64).to_be_bytes());
        out.extend(body);
        out.extend(&plain[data..]);
        out
    }

    fn decode(bytes: &[u8]) -> Decoded {
        FrustbiteAudio::open_memory(bytes, None)
            .unwrap()
            .decode()
            .unwrap()
    }

    /// `bytes` with the `data` chunk size set to -1.
    fn open_ended(bytes: &[u8]) -> Vec<u8> {
        let mut out = bytes.to_vec();
        let data = out.windows(4).position(|w| w == b"data").unwrap();
        out[data + 4..data + 12].copy_from_slice(&(-1i64).to_be_bytes());
        out
    }

    #[test]
    fn caf_tags_round_trip_on_our_caf() {
        let plain = our_caf();
        assert!(
            info_bodies(&plain).is_empty(),
            "precondition: no info chunk"
        );
        assert_eq!(read(&plain), None);

        let tagged = tagged_caf();
        assert_eq!(read(&tagged), Some(full_fields()));
        let kinds = kinds(&tagged);
        assert_eq!(kinds.iter().filter(|k| *k == b"info").count(), 1);
        let info = kinds.iter().position(|k| k == b"info").unwrap();
        assert_eq!(kinds.get(info + 1), Some(b"data"), "{kinds:?}");
        // Every other chunk is unchanged.
        let without_info: Vec<_> = chunks(&tagged)
            .into_iter()
            .filter(|(kind, _, _)| kind != b"info")
            .collect();
        assert_eq!(without_info, chunks(&plain));

        let (before, after) = (decode(&plain), decode(&tagged));
        assert_eq!(after.frames(), 48_000);
        assert_eq!(after.samples, before.samples);
    }

    #[test]
    fn caf_tags_raw_keys_are_apples() {
        let tagged = tagged_caf();
        let expected = [
            ("title", "Голосовое 1 🎙"),
            ("artist", "frustbite"),
            ("album", "Voice notes"),
            ("album artist", "Various"),
            ("genre", "Speech"),
            ("comments", "recorded on a phone"),
            ("year", "2026"),
            ("track number", "3/12"),
            ("disc number", "1/2"),
        ];
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        assert_eq!(entries(&tagged), expected);
    }

    #[test]
    fn caf_tags_replace_keeps_foreign_keys() {
        let apple = fixture("tone_apple.caf");
        assert_eq!(
            read(&apple),
            Some(TagFields::default()),
            "only foreign keys"
        );
        let tags = TagFields {
            title: Some("x".to_owned()),
            ..TagFields::default()
        };
        let tagged = write_caf_tags(&apple, &tags).unwrap();
        assert_eq!(info_bodies(&tagged).len(), 1);
        assert_eq!(read(&tagged), Some(tags));
        let entries = entries(&tagged);
        let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "approximate duration in seconds",
                "source bit depth",
                "title"
            ]
        );
        assert_eq!(entry(&tagged, "source bit depth").as_deref(), Some("I16"));
        // The chunk is replaced where it was.
        let kinds_before = kinds(&apple);
        assert_eq!(kinds(&tagged), kinds_before);
        assert_eq!(decode(&tagged).samples, decode(&apple).samples);
    }

    #[test]
    fn caf_tags_second_info_chunk_is_dropped() {
        let once = caf_with_info(&[("title", "first"), ("source bit depth", "I16")]);
        let data = once.windows(4).position(|w| w == b"data").unwrap();
        let info = once.windows(4).position(|w| w == b"info").unwrap();
        let mut twice = once[..data].to_vec();
        twice.extend(&once[info..data]);
        twice.extend(&once[data..]);
        assert_eq!(info_bodies(&twice).len(), 2, "precondition");
        let tags = TagFields {
            artist: Some("a".to_owned()),
            ..TagFields::default()
        };
        let tagged = write_caf_tags(&twice, &tags).unwrap();
        assert_eq!(read(&tagged), Some(tags));
        assert_eq!(
            entries(&tagged),
            [
                ("source bit depth".to_owned(), "I16".to_owned()),
                ("artist".to_owned(), "a".to_owned())
            ]
        );
    }

    #[test]
    fn caf_tags_data_size_unknown() {
        let open = fixture("tone_apple_open.caf");
        assert_eq!(chunks(&open).last().unwrap().1, -1, "precondition");
        let frames = decode(&open).frames();
        assert_eq!(frames, 144_000);
        // Replacing Apple's `info` chunk, and inserting one into our CAF.
        for file in [open, open_ended(&our_caf())] {
            let tagged = write_caf_tags(&file, &full_fields()).unwrap();
            let chunks = chunks(&tagged);
            let (kind, size, _) = chunks.last().unwrap();
            assert_eq!((kind, *size), (b"data", -1));
            assert_eq!(info_bodies(&tagged).len(), 1);
            assert_eq!(read(&tagged), Some(full_fields()));
            assert_eq!(decode(&tagged).frames(), decode(&file).frames());
        }
    }

    #[test]
    fn caf_tags_null_fields_removed() {
        let both = TagFields {
            title: Some("t".to_owned()),
            artist: Some("a".to_owned()),
            ..TagFields::default()
        };
        let title_only = TagFields {
            artist: None,
            ..both.clone()
        };
        let plain = our_caf();
        let once = write_caf_tags(&plain, &both).unwrap();
        assert_eq!(read(&once), Some(both));
        let twice = write_caf_tags(&once, &title_only).unwrap();
        assert_eq!(read(&twice), Some(title_only));
        assert_eq!(entry(&twice, "artist"), None);
        // Removing every field leaves no `info` chunk behind.
        let none = write_caf_tags(&twice, &TagFields::default()).unwrap();
        assert!(info_bodies(&none).is_empty());
        assert_eq!(read(&none), None);
        assert_eq!(none, plain);
    }

    #[test]
    fn caf_tags_track_formats() {
        let track = |track, track_total| TagFields {
            track,
            track_total,
            disc: track,
            disc_total: track_total,
            ..TagFields::default()
        };
        let alone = write_caf_tags(&our_caf(), &track(Some(3), None)).unwrap();
        assert_eq!(entry(&alone, "track number").as_deref(), Some("3"));
        assert_eq!(entry(&alone, "disc number").as_deref(), Some("3"));
        let with_total = write_caf_tags(&our_caf(), &track(Some(3), Some(12))).unwrap();
        assert_eq!(entry(&with_total, "track number").as_deref(), Some("3/12"));
        assert_eq!(entry(&with_total, "disc number").as_deref(), Some("3/12"));
        let total_only = write_caf_tags(&our_caf(), &track(None, Some(12))).unwrap();
        assert_eq!(entry(&total_only, "track number").as_deref(), Some("0/12"));
        assert_eq!(read(&total_only), Some(track(None, Some(12))));

        for (raw, expected) in [
            ("3", track(Some(3), None)),
            ("3/12", track(Some(3), Some(12))),
            (" 3 / 12 ", track(Some(3), Some(12))),
            ("abc", track(None, None)),
            ("0/12", track(None, Some(12))),
            ("0", track(None, None)),
        ] {
            let bytes = caf_with_info(&[("track number", raw), ("disc number", raw)]);
            assert_eq!(read(&bytes), Some(expected), "{raw:?}");
        }
    }

    #[test]
    fn caf_tags_read_trims_text_and_year() {
        let bytes = caf_with_info(&[
            ("title", "  spaced  "),
            ("artist", "   "),
            ("year", "2026-05-01"),
            ("Title", "wrong case"),
        ]);
        let tags = read(&bytes).unwrap();
        assert_eq!(tags.title.as_deref(), Some("spaced"));
        assert_eq!(tags.artist, None);
        assert_eq!(tags.year, Some(2026));
    }

    #[test]
    fn caf_tags_rejects_nul_in_a_value() {
        let tags = TagFields {
            title: Some("a\0b".to_owned()),
            ..TagFields::default()
        };
        assert_eq!(
            write_caf_tags(&our_caf(), &tags),
            Err(Code::InvalidParameter)
        );
    }

    #[test]
    fn caf_tags_rejects_non_caf() {
        let tags = full_fields();
        for name in ["tone.flac", "corrupt.bin"] {
            let bytes = fixture(name);
            assert_eq!(
                write_caf_tags(&bytes, &tags),
                Err(Code::DecodingError),
                "{name}"
            );
            assert_eq!(read(&bytes), None, "{name}");
        }
        let apple = fixture("tone_apple.caf");
        for len in (0..apple.len()).step_by(7) {
            let prefix = &apple[..len];
            let _ = read(prefix);
            if let Ok(tagged) = write_caf_tags(prefix, &tags) {
                assert_eq!(read(&tagged), Some(tags.clone()), "{len}");
            }
        }
    }

    /// A field written back unchanged keeps its entries as they are: a full date, a second
    /// value, a track pair spelled differently. A changed field replaces all of its entries.
    #[test]
    fn caf_tags_unchanged_fields_stay() {
        let bytes = caf_with_info(&[
            ("year", "2019-05-12"),
            ("genre", "Rock"),
            ("genre", "Pop"),
            ("track number", " 3 / 12 "),
            ("source bit depth", "I16"),
        ]);
        let read_back = read(&bytes).unwrap();
        assert_eq!(read_back.year, Some(2019));
        assert_eq!(read_back.genre.as_deref(), Some("Rock"));
        let retitled = TagFields {
            title: Some("new".to_owned()),
            ..read_back.clone()
        };
        let out = write_caf_tags(&bytes, &retitled).unwrap();
        assert_eq!(read(&out), Some(retitled));
        let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            let owned = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
            pairs.iter().map(owned).collect()
        };
        assert_eq!(
            entries(&out),
            pairs(&[
                ("year", "2019-05-12"),
                ("genre", "Rock"),
                ("genre", "Pop"),
                ("track number", " 3 / 12 "),
                ("source bit depth", "I16"),
                ("title", "new"),
            ])
        );
        let changed = TagFields {
            year: Some(2020),
            genre: Some("Jazz".to_owned()),
            track_total: Some(13),
            ..read_back
        };
        let out = write_caf_tags(&bytes, &changed).unwrap();
        assert_eq!(read(&out), Some(changed));
        assert_eq!(
            entries(&out),
            pairs(&[
                ("source bit depth", "I16"),
                ("genre", "Jazz"),
                ("year", "2020"),
                ("track number", "3/13"),
            ])
        );
    }

    /// Values outside the writer's ranges read as none.
    #[test]
    fn caf_tags_out_of_range_numbers_read_as_none() {
        let bytes = caf_with_info(&[
            ("year", "20190"),
            ("track number", "70000/3"),
            ("disc number", "2/65536"),
        ]);
        let expected = TagFields {
            track_total: Some(3),
            disc: Some(2),
            ..TagFields::default()
        };
        assert_eq!(read(&bytes), Some(expected));
    }

    /// An `info` chunk over 16 MB is not read (no tags) nor rewritten (`DecodingError`).
    #[test]
    fn caf_tags_huge_info_chunk() {
        let pad = "x".repeat(16 * 1024 * 1024);
        let bytes = caf_with_info(&[("title", "t"), ("padding", &pad)]);
        assert_eq!(read(&bytes), None);
        let tags = full_fields();
        assert_eq!(write_caf_tags(&bytes, &tags), Err(Code::DecodingError));
        let small = caf_with_info(&[("title", "t"), ("padding", &pad[..1000])]);
        assert!(read(&small).is_some());
    }
}
