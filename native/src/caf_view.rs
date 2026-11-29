//! A consistent view of an Opus CAF that Symphonia's CAF demuxer would refuse.
//!
//! Symphonia 0.6.1 opens a CAF only when its `data` chunk is complete: it skips the declared
//! size and fails at the end of a file that is cut short (a partial download, an interrupted
//! recording), and with an unknown size (-1) it reads the audio as the next chunk header. A
//! `pakt` can also claim more valid frames than its packets hold.
//!
//! For such a file this module builds a fresh header (the original `desc`, `kuki` and `chan`
//! chunks, a `pakt` for the packets that are really there, and a `data` chunk of their size)
//! and serves the original audio bytes after it, without copying them. A consistent file is
//! passed through untouched.

use std::io::{self, Read, Seek, SeekFrom};

use symphonia::core::io::MediaSource;

use crate::error::FrustbiteErrorCode as Code;

/// Largest `desc`, `kuki` or `chan` body accepted; real ones are 32, 28 and 12 bytes.
const MAX_SMALL_CHUNK: i64 = 4096;

/// Most frames an Opus packet holds: 120 ms at 48 kHz.
const MAX_FRAMES_PER_PACKET: u64 = 5760;

/// Returns `source` itself, or a repaired view of it when it is an Opus CAF that needs one.
/// An Opus CAF whose description no Opus stream can have (constant packet bytes, or 0 or more
/// than 5760 frames per packet) is a `DecodingError`: decoding it would misread the packets.
/// A read error while scanning leaves the source as it is, for the demuxer to report.
pub(crate) fn view(mut source: Box<dyn MediaSource>) -> Result<Box<dyn MediaSource>, Code> {
    let plan = plan(&mut source);
    if source.seek(SeekFrom::Start(0)).is_err() {
        return Ok(source);
    }
    match plan {
        Ok(Outcome::Repair(plan)) => Ok(Box::new(CafView {
            header: plan.header,
            inner: source,
            data_offset: plan.data_offset,
            data_len: plan.data_len,
            pos: 0,
        })),
        Ok(Outcome::Invalid) => Err(Code::DecodingError),
        Ok(Outcome::Pass) | Err(_) => Ok(source),
    }
}

/// What to do with a source.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// Not an Opus CAF, or one Symphonia reads as it is.
    Pass,
    /// An Opus CAF that cannot be right.
    Invalid,
    /// An Opus CAF served through a repaired view.
    Repair(Plan),
}

/// What a repaired view serves: `header`, then `data_len` bytes of the source from
/// `data_offset`.
#[derive(Debug, PartialEq)]
struct Plan {
    header: Vec<u8>,
    data_offset: u64,
    data_len: u64,
}

/// The parts of an Opus CAF the plan needs.
struct Scan {
    desc: Vec<u8>,
    frames_per_packet: u64,
    kuki: Option<Vec<u8>>,
    chan: Option<Vec<u8>>,
    valid_frames: i64,
    priming: i32,
    /// The `pakt` body, whose varints are copied for the kept packets.
    pakt: Vec<u8>,
    /// Each packet's size, and the `pakt` body offset where its varint ends.
    packets: Vec<(u64, usize)>,
    /// Declared `data` size without the edit count; `None` for -1 (unknown).
    data_size: Option<u64>,
    edit_count: [u8; 4],
    /// Offset of the first audio byte (after the edit count).
    payload: u64,
}

fn plan<R: Read + Seek>(source: &mut R) -> io::Result<Outcome> {
    let file_len = source.seek(SeekFrom::End(0))?;
    source.seek(SeekFrom::Start(0))?;
    let scan = match scan(source, file_len)? {
        Scanned::Opus(scan) => scan,
        Scanned::Other => return Ok(Outcome::Pass),
        Scanned::Invalid => return Ok(Outcome::Invalid),
    };
    let available = file_len.saturating_sub(scan.payload);
    let limit = scan.data_size.map_or(available, |size| size.min(available));
    // Keep the packets that are wholly there. An Opus packet is never empty (RFC 6716, 3.4):
    // a zero size ends the list, or a tiny file could decode to concealment for millions of
    // listed empty packets.
    let mut kept = 0usize;
    let mut kept_bytes = 0u64;
    for &(size, _) in &scan.packets {
        match kept_bytes.checked_add(size) {
            Some(total) if size > 0 && total <= limit => {
                kept += 1;
                kept_bytes = total;
            }
            _ => break,
        }
    }
    let priming = i64::from(scan.priming.max(0));
    let capacity = (kept as u64)
        .checked_mul(scan.frames_per_packet)
        .and_then(|frames| i64::try_from(frames).ok())
        .unwrap_or(i64::MAX)
        .saturating_sub(priming)
        .max(0);
    let valid = scan.valid_frames.min(capacity);
    let consistent = scan.data_size.is_some_and(|size| size <= available)
        && kept == scan.packets.len()
        && valid == scan.valid_frames;
    if consistent {
        return Ok(Outcome::Pass);
    }

    let mut header = b"caff".to_vec();
    header.extend_from_slice(&1u16.to_be_bytes());
    header.extend_from_slice(&0u16.to_be_bytes());
    push_chunk(&mut header, b"desc", &scan.desc);
    if let Some(kuki) = &scan.kuki {
        push_chunk(&mut header, b"kuki", kuki);
    }
    if let Some(chan) = &scan.chan {
        push_chunk(&mut header, b"chan", chan);
    }
    let remainder = capacity.saturating_sub(valid);
    let mut pakt = Vec::new();
    pakt.extend_from_slice(&(kept as i64).to_be_bytes());
    pakt.extend_from_slice(&valid.to_be_bytes());
    pakt.extend_from_slice(&scan.priming.to_be_bytes());
    pakt.extend_from_slice(&i32::try_from(remainder).unwrap_or(i32::MAX).to_be_bytes());
    // The kept packets' varints are a prefix of the original ones.
    let varints_end = kept.checked_sub(1).map_or(24, |last| scan.packets[last].1);
    pakt.extend_from_slice(&scan.pakt[24..varints_end]);
    push_chunk(&mut header, b"pakt", &pakt);
    header.extend_from_slice(b"data");
    let data_size = i64::try_from(kept_bytes)
        .unwrap_or(i64::MAX)
        .saturating_add(4);
    header.extend_from_slice(&data_size.to_be_bytes());
    header.extend_from_slice(&scan.edit_count);
    Ok(Outcome::Repair(Plan {
        header,
        data_offset: scan.payload,
        data_len: kept_bytes,
    }))
}

/// What [`scan`] found.
enum Scanned {
    /// Not an Opus CAF, or one laid out in a way the view does not handle (no `pakt` before
    /// `data`): passed through.
    Other,
    /// An Opus `desc` no Opus stream can have.
    Invalid,
    Opus(Scan),
}

/// Reads the chunks up to `data` (or to the end of a file cut just before it).
fn scan<R: Read + Seek>(source: &mut R, file_len: u64) -> io::Result<Scanned> {
    use Scanned::{Invalid, Other};
    let mut magic = [0u8; 8];
    if source.read_exact(&mut magic).is_err() || &magic[..4] != b"caff" {
        return Ok(Other);
    }
    let mut desc: Option<Vec<u8>> = None;
    let mut kuki = None;
    let mut chan = None;
    let mut pakt: Option<(Vec<u8>, ParsedPakt)> = None;
    loop {
        let start = source.stream_position()?;
        let mut head = [0u8; 12];
        if source.read_exact(&mut head).is_err() {
            // Cut exactly before `data` (or a chunk after the `pakt`): no audio is there.
            return Ok(match (desc, pakt) {
                (Some(desc), Some((body, parsed))) if start == file_len => Scanned::Opus(
                    opus_scan(desc, kuki, chan, body, parsed, Some(0), [0; 4], file_len),
                ),
                _ => Other,
            });
        }
        let kind: [u8; 4] = head[..4].try_into().expect("4 bytes");
        let size = i64::from_be_bytes(head[4..].try_into().expect("8 bytes"));
        let pos = source.stream_position()?;
        match &kind {
            b"data" => {
                let (Some(desc), Some((body, parsed))) = (desc, pakt) else {
                    return Ok(Other);
                };
                let mut edit_count = [0u8; 4];
                if size != -1 && size < 4 || source.read_exact(&mut edit_count).is_err() {
                    return Ok(Other);
                }
                let data_size = (size != -1).then(|| size as u64 - 4);
                return Ok(Scanned::Opus(opus_scan(
                    desc,
                    kuki,
                    chan,
                    body,
                    parsed,
                    data_size,
                    edit_count,
                    pos + 4,
                )));
            }
            b"desc" | b"kuki" | b"chan" => {
                if !(0..=MAX_SMALL_CHUNK).contains(&size) {
                    return Ok(Other);
                }
                let mut body = vec![0u8; size as usize];
                if source.read_exact(&mut body).is_err() {
                    return Ok(Other);
                }
                match &kind {
                    b"desc" => {
                        if body.len() != 32 || &body[8..12] != b"opus" || desc.is_some() {
                            return Ok(Other);
                        }
                        // Opus in CAF: variable bytes and a constant 1..=5760 frames per packet.
                        let word =
                            |at: usize| u32::from_be_bytes(body[at..at + 4].try_into().expect("4"));
                        let frames = u64::from(word(20));
                        if word(16) != 0 || frames == 0 || frames > MAX_FRAMES_PER_PACKET {
                            return Ok(Invalid);
                        }
                        desc = Some(body);
                    }
                    b"kuki" => kuki = Some(body),
                    _ => chan = Some(body),
                }
            }
            b"pakt" => {
                if pakt.is_some() || size < 24 || size as u64 > file_len.saturating_sub(pos) {
                    return Ok(Other);
                }
                let mut body = vec![0u8; size as usize];
                if source.read_exact(&mut body).is_err() {
                    return Ok(Other);
                }
                let Some(parsed) = parse_pakt(&body) else {
                    return Ok(Other);
                };
                pakt = Some((body, parsed));
            }
            _ => {
                if size < 0 || size as u64 > file_len.saturating_sub(pos) {
                    return Ok(Other);
                }
                source.seek(SeekFrom::Current(size))?;
            }
        }
    }
}

/// `(valid frames, priming, (size, varint end) per packet)` of a `pakt` body.
type ParsedPakt = (i64, i32, Vec<(u64, usize)>);

#[allow(clippy::too_many_arguments)]
fn opus_scan(
    desc: Vec<u8>,
    kuki: Option<Vec<u8>>,
    chan: Option<Vec<u8>>,
    pakt: Vec<u8>,
    (valid_frames, priming, packets): ParsedPakt,
    data_size: Option<u64>,
    edit_count: [u8; 4],
    payload: u64,
) -> Scan {
    let frames_per_packet = u64::from(u32::from_be_bytes(
        desc[20..24].try_into().expect("4 bytes"),
    ));
    Scan {
        desc,
        frames_per_packet,
        kuki,
        chan,
        valid_frames,
        priming,
        pakt,
        packets,
        data_size,
        edit_count,
        payload,
    }
}

/// The `pakt` body fields; `None` when it is malformed.
fn parse_pakt(body: &[u8]) -> Option<ParsedPakt> {
    let packets = i64::from_be_bytes(body[0..8].try_into().ok()?);
    let valid_frames = i64::from_be_bytes(body[8..16].try_into().ok()?);
    let priming = i32::from_be_bytes(body[16..20].try_into().ok()?);
    // Every size takes at least one byte, so the count is bounded by the body.
    let packets = usize::try_from(packets).ok()?;
    if valid_frames < 0 || packets > body.len() - 24 {
        return None;
    }
    let mut sizes = Vec::with_capacity(packets);
    let mut at = 24;
    for _ in 0..packets {
        let mut value = 0u64;
        loop {
            let byte = *body.get(at)?;
            at += 1;
            value = value.checked_mul(128)? | u64::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                break;
            }
        }
        sizes.push((value, at));
    }
    Some((valid_frames, priming, sizes))
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(kind);
    out.extend_from_slice(&(body.len() as i64).to_be_bytes());
    out.extend_from_slice(body);
}

/// `header`, then `data_len` bytes of `inner` from `data_offset`.
struct CafView {
    header: Vec<u8>,
    inner: Box<dyn MediaSource>,
    data_offset: u64,
    data_len: u64,
    pos: u64,
}

impl CafView {
    fn len(&self) -> u64 {
        self.header.len() as u64 + self.data_len
    }
}

impl Read for CafView {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let header_len = self.header.len() as u64;
        if self.pos < header_len {
            let start = self.pos as usize;
            let n = buf.len().min(self.header.len() - start);
            buf[..n].copy_from_slice(&self.header[start..start + n]);
            self.pos += n as u64;
            return Ok(n);
        }
        let offset = self.pos - header_len;
        let left = self.data_len.saturating_sub(offset);
        if left == 0 || buf.is_empty() {
            return Ok(0);
        }
        self.inner
            .seek(SeekFrom::Start(self.data_offset + offset))?;
        let n = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        let read = self.inner.read(&mut buf[..n])?;
        self.pos += read as u64;
        Ok(read)
    }
}

impl Seek for CafView {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(delta) => self.len().checked_add_signed(delta),
            SeekFrom::Current(delta) => self.pos.checked_add_signed(delta),
        };
        let target =
            target.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before 0"))?;
        self.pos = target;
        Ok(target)
    }
}

impl MediaSource for CafView {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn plan_of(bytes: &[u8]) -> Outcome {
        plan(&mut Cursor::new(bytes)).unwrap()
    }

    fn served(bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        view(Box::new(Cursor::new(bytes.to_vec())))
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        out
    }

    #[test]
    fn varints_round_trip() {
        // BER varints: 7-bit groups, most significant first, high bit on all but the last.
        for (bytes, value) in [
            (&[0x00][..], 0u64),
            (&[0x7F], 127),
            (&[0x81, 0x00], 128),
            (&[0x82, 0x2C], 300),
            (&[0xFF, 0x7F], 16_383),
            (&[0x81, 0x80, 0x00], 16_384),
            (&[0x8F, 0xFF, 0xFF, 0xFF, 0x7F], u64::from(u32::MAX)),
        ] {
            let mut body = vec![0u8; 24];
            body[7] = 1;
            body.extend_from_slice(bytes);
            let end = body.len();
            assert_eq!(parse_pakt(&body).unwrap().2, vec![(value, end)], "{value}");
        }
    }

    #[test]
    fn non_caf_and_non_opus_pass_through() {
        assert_eq!(plan_of(b""), Outcome::Pass);
        assert_eq!(plan_of(b"RIFF\0\0\0\0WAVE"), Outcome::Pass);
        // A PCM CAF: `desc` format `lpcm`, then `data`.
        let mut lpcm = b"caff\0\x01\0\0desc".to_vec();
        lpcm.extend_from_slice(&32i64.to_be_bytes());
        lpcm.extend_from_slice(&48_000f64.to_be_bytes());
        lpcm.extend_from_slice(b"lpcm");
        lpcm.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 16]);
        lpcm.extend_from_slice(b"data");
        lpcm.extend_from_slice(&8i64.to_be_bytes());
        lpcm.extend_from_slice(&[0, 0, 0, 0, 1, 2, 3, 4]);
        assert_eq!(plan_of(&lpcm), Outcome::Pass);
        assert_eq!(served(&lpcm), lpcm);
        let wav = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../packages/frustbite/test/fixtures/tone.wav"
        ))
        .unwrap();
        assert_eq!(served(&wav), wav);
    }

    #[test]
    fn malformed_pakt_is_rejected() {
        // Count larger than the body can hold; a varint running off the end; negative frames.
        let mut body = vec![0u8; 24];
        body[7] = 5;
        body.push(1);
        assert_eq!(parse_pakt(&body), None);
        let mut body = vec![0u8; 25];
        body[7] = 1;
        body[24] = 0x80;
        assert_eq!(parse_pakt(&body), None);
        let mut body = vec![0u8; 25];
        body[7] = 1;
        body[8] = 0x80;
        assert_eq!(parse_pakt(&body), None);
    }

    #[test]
    fn view_reads_and_seeks_across_the_header_boundary() {
        let mut v = CafView {
            header: b"HEAD".to_vec(),
            inner: Box::new(Cursor::new(b"xxDATAyy".to_vec())),
            data_offset: 2,
            data_len: 4,
            pos: 0,
        };
        let mut all = Vec::new();
        v.read_to_end(&mut all).unwrap();
        assert_eq!(all, b"HEADDATA");
        assert_eq!(v.byte_len(), Some(8));
        v.seek(SeekFrom::Start(3)).unwrap();
        let mut two = [0u8; 2];
        v.read_exact(&mut two).unwrap();
        assert_eq!(&two, b"DD");
        v.seek(SeekFrom::End(-1)).unwrap();
        let mut last = Vec::new();
        v.read_to_end(&mut last).unwrap();
        assert_eq!(last, b"A");
        assert!(v.seek(SeekFrom::Current(-100)).is_err());
    }
}
