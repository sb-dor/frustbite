//! Opus in CAF (Apple Core Audio Format), laid out like Apple's `afconvert` output.
//!
//! Reading goes through Symphonia's CAF demuxer; `opus.rs` accepts the Apple magic cookie
//! and `probe.rs` takes the pre-skip and length from the packet table. A cut-short or
//! unknown-size file reaches the demuxer through the consistent view in `caf_view.rs`.

use crate::opus_enc::{FRAME, OpusPackets, RATE};

/// `kAudioChannelLayoutTag_Mono` and `kAudioChannelLayoutTag_Stereo`.
const LAYOUT_MONO: u32 = (100 << 16) | 1;
const LAYOUT_STEREO: u32 = (101 << 16) | 2;

/// Writes `packets` as Opus in CAF: header `caff` version 1, then `desc`, `kuki` (Apple's
/// 28-byte Opus cookie; a 24-byte one plays in AVPlayer only), `chan`, `pakt` (priming =
/// pre-skip, remainder = the padding after the valid frames) and `data`. `packets` must be
/// mono or stereo.
pub fn write_caf(packets: &OpusPackets) -> Vec<u8> {
    let frame = FRAME as u32;
    let channels = packets.channels;
    let count = packets.packets.len() as u64;
    let remainder = (count * u64::from(frame))
        .saturating_sub(u64::from(packets.pre_skip) + packets.valid_frames);
    let data_len: usize = packets.packets.iter().map(Vec::len).sum();

    let mut out = Vec::with_capacity(data_len + 256 + packets.packets.len() * 2);
    out.extend(b"caff");
    out.extend(1u16.to_be_bytes());
    out.extend(0u16.to_be_bytes());

    let mut desc = f64::from(RATE).to_be_bytes().to_vec();
    desc.extend(b"opus");
    // Format flags, bytes per packet (variable), frames per packet, channels, bits per channel.
    push_u32s(&mut desc, &[0, 0, frame, channels, 0]);
    push_chunk(&mut out, b"desc", &desc);

    let mut kuki = Vec::with_capacity(28);
    push_u32s(
        &mut kuki,
        &[0x800, RATE, frame, (-1000i32) as u32, channels, 0, 0],
    );
    push_chunk(&mut out, b"kuki", &kuki);

    let layout = if channels == 1 {
        LAYOUT_MONO
    } else {
        LAYOUT_STEREO
    };
    let mut chan = Vec::with_capacity(12);
    // Layout tag, channel bitmap, channel description count.
    push_u32s(&mut chan, &[layout, 0, 0]);
    push_chunk(&mut out, b"chan", &chan);

    // Packet count and valid frames (i64), priming and remainder frames (i32), then the sizes.
    let mut pakt = count.to_be_bytes().to_vec();
    pakt.extend(packets.valid_frames.to_be_bytes());
    push_u32s(&mut pakt, &[packets.pre_skip.into(), remainder as u32]);
    for packet in &packets.packets {
        push_varint(&mut pakt, packet.len() as u64);
    }
    push_chunk(&mut out, b"pakt", &pakt);

    out.extend(b"data");
    out.extend((4 + data_len as u64).to_be_bytes());
    // Edit count.
    out.extend(0u32.to_be_bytes());
    for packet in &packets.packets {
        out.extend(packet);
    }
    out
}

fn push_u32s(out: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        out.extend(value.to_be_bytes());
    }
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend(kind);
    out.extend((body.len() as u64).to_be_bytes());
    out.extend(body);
}

/// Appends `value` as a BER varint: 7-bit groups, most significant first, with the high bit
/// set on every byte but the last.
fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    let mut groups = [0u8; 10];
    let mut len = 0;
    loop {
        groups[len] = (value & 0x7F) as u8;
        len += 1;
        value >>= 7;
        if value == 0 {
            break;
        }
    }
    for i in (0..len).rev() {
        out.push(groups[i] | if i > 0 { 0x80 } else { 0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{OpusApplication, OpusContainer, OpusSettings};
    use crate::error::FrustbiteErrorCode as Code;
    use crate::opus_enc::encode_opus;
    use crate::probe::{FrustbiteAudio, FrustbiteCodec, FrustbiteContainer};

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../packages/frustbite/test/fixtures/"
    );

    fn u32_at(data: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
    }

    fn u64_at(data: &[u8], at: usize) -> u64 {
        u64::from_be_bytes(data[at..at + 8].try_into().unwrap())
    }

    /// Splits a CAF file after its 8-byte header into `(type, body)` chunks.
    fn chunks(data: &[u8]) -> Vec<(&[u8], &[u8])> {
        let mut out = Vec::new();
        let mut at = 8;
        while at < data.len() {
            let kind = &data[at..at + 4];
            let size = usize::try_from(u64_at(data, at + 4)).unwrap();
            out.push((kind, &data[at + 12..at + 12 + size]));
            at += 12 + size;
        }
        assert_eq!(at, data.len());
        out
    }

    /// Reads one BER varint (7-bit groups, high bit set on all but the last byte).
    fn varint(data: &[u8], at: &mut usize) -> u64 {
        let mut value = 0u64;
        loop {
            let byte = data[*at];
            *at += 1;
            value = (value << 7) | u64::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return value;
            }
        }
    }

    #[test]
    fn caf_layout_matches_apple() {
        for (channels, tag) in [(1u32, 100u32 << 16 | 1), (2, 101 << 16 | 2)] {
            // Sizes cover one-, two- and three-byte varints.
            let sizes = [3usize, 127, 128, 300, 20_000];
            let packets = OpusPackets {
                channels,
                pre_skip: 312,
                valid_frames: 4_000,
                packets: sizes
                    .iter()
                    .enumerate()
                    .map(|(i, &n)| vec![i as u8; n])
                    .collect(),
            };
            let bytes = write_caf(&packets);
            assert_eq!(&bytes[..8], b"caff\x00\x01\x00\x00");
            let chunks = chunks(&bytes);
            let kinds: Vec<&[u8]> = chunks.iter().map(|(kind, _)| *kind).collect();
            assert_eq!(kinds, [b"desc", b"kuki", b"chan", b"pakt", b"data"]);

            let desc = chunks[0].1;
            assert_eq!(desc.len(), 32);
            assert_eq!(f64::from_be_bytes(desc[..8].try_into().unwrap()), 48_000.0);
            assert_eq!(&desc[8..12], b"opus");
            let fields: Vec<u32> = (12..32).step_by(4).map(|at| u32_at(desc, at)).collect();
            assert_eq!(fields, [0, 0, 960, channels, 0]);

            let kuki = chunks[1].1;
            assert_eq!(kuki.len(), 28);
            let fields: Vec<u32> = (0..28).step_by(4).map(|at| u32_at(kuki, at)).collect();
            assert_eq!(
                fields,
                [0x800, 48_000, 960, (-1000i32) as u32, channels, 0, 0]
            );

            assert_eq!(chunks[2].1, [tag.to_be_bytes(), [0; 4], [0; 4]].concat());

            let pakt = chunks[3].1;
            assert_eq!(u64_at(pakt, 0), sizes.len() as u64);
            assert_eq!(u64_at(pakt, 8), 4_000);
            assert_eq!(u32_at(pakt, 16), 312);
            assert_eq!(u32_at(pakt, 20), 5 * 960 - 312 - 4_000);
            let mut at = 24;
            let read: Vec<usize> = sizes
                .iter()
                .map(|_| varint(pakt, &mut at) as usize)
                .collect();
            assert_eq!(read, sizes);
            assert_eq!(at, pakt.len());

            let data = chunks[4].1;
            assert_eq!(u32_at(data, 0), 0);
            assert_eq!(&data[4..], packets.packets.concat());
        }
    }

    fn settings(application: OpusApplication, channels: Option<u32>, bitrate: u32) -> OpusSettings {
        OpusSettings {
            application,
            channels,
            bitrate,
            container: OpusContainer::Caf,
            complexity: 10,
            vbr: true,
        }
    }

    fn sine(frames: usize, channels: u32) -> crate::decode::Decoded {
        let samples = (0..frames)
            .flat_map(|i| {
                (0..channels).map(move |c| {
                    let t = i as f32 / 48_000.0;
                    (t * 440.0 * (1.0 + c as f32) * std::f32::consts::TAU).sin() * 0.5
                })
            })
            .collect();
        crate::decode::Decoded {
            samples,
            sample_rate: 48_000,
            channels,
        }
    }

    #[test]
    fn caf_round_trip_exact_length() {
        let voice = settings(OpusApplication::Voip, Some(1), 24_000);
        let music = settings(OpusApplication::Audio, None, 96_000);
        for (name, settings, channels) in [("voice", voice, 1), ("music", music, 2)] {
            for frames in [48_000usize, 100, 0] {
                let bytes = encode_opus(sine(frames, channels), &settings).unwrap();
                let audio = FrustbiteAudio::open_memory(&bytes, None).unwrap();
                let info = audio.info().unwrap();
                assert_eq!(info.container, FrustbiteContainer::Caf as u32, "{name}");
                assert_eq!(info.codec, FrustbiteCodec::Opus as u32, "{name}");
                assert_eq!(info.sample_rate, 48_000, "{name}");
                assert_eq!(info.channels, channels, "{name}");
                assert_eq!(info.total_frames, frames as u64, "{name} {frames}");
                let decoded = audio.decode().unwrap();
                assert_eq!(decoded.channels, channels, "{name}");
                assert_eq!(decoded.frames(), frames, "{name} {frames}");
            }
        }
    }

    /// Apple writes the `pakt` counts at the `desc` rate; frustbite decodes at 48 kHz.
    #[test]
    fn caf_reads_apple_16k_fixture() {
        let audio =
            FrustbiteAudio::open_file(format!("{FIXTURES}tone_apple_16k.caf"), None).unwrap();
        let info = audio.info().unwrap();
        assert_eq!(info.container, FrustbiteContainer::Caf as u32);
        assert_eq!(info.codec, FrustbiteCodec::Opus as u32);
        assert_eq!((info.sample_rate, info.channels), (48_000, 1));
        // `afinfo tone_apple_16k.caf`: 48000 valid frames + 104 priming + 216 remainder at
        // 16 kHz, so 144000 frames at 48 kHz.
        assert_eq!(info.total_frames, 144_000);
        let decoded = audio.decode().unwrap();
        assert_eq!(decoded.frames(), 144_000);
        assert!(rms(&decoded.samples) > 0.1);
    }

    /// Our own CAF with the `desc` and `kuki` rates patched.
    fn caf_at_rate(desc_rate: f64, cookie_rate: u32) -> Vec<u8> {
        let mut bytes = encode_opus(
            sine(960, 1),
            &settings(OpusApplication::Voip, Some(1), 24_000),
        )
        .unwrap();
        // Header (8) + `desc` chunk header (12); `kuki` body starts after `desc` (32) + 12.
        bytes[20..28].copy_from_slice(&desc_rate.to_be_bytes());
        bytes[68..72].copy_from_slice(&cookie_rate.to_be_bytes());
        bytes
    }

    #[test]
    fn caf_rejects_non_opus_rate() {
        let open = |bytes: Vec<u8>| FrustbiteAudio::open_memory(&bytes, None).err();
        assert_eq!(
            open(caf_at_rate(44_100.0, 44_100)),
            Some(Code::UnsupportedFormat)
        );
        // `desc` and `kuki` must agree.
        assert_eq!(
            open(caf_at_rate(16_000.0, 48_000)),
            Some(Code::DecodingError)
        );
        assert_eq!(open(caf_at_rate(48_000.0, 48_000)), None);
    }

    /// Opens `bytes` and decodes them: `Ok(frames)` or the error code. Never panics.
    fn open_and_decode(bytes: &[u8]) -> Result<usize, Code> {
        let audio = FrustbiteAudio::open_memory(bytes, None)?;
        audio.info()?;
        Ok(audio.decode()?.frames())
    }

    // Offsets in a `write_caf` file: header 8, `desc` chunk 12 + 32, `kuki` chunk 12 + 28 (body
    // at 64, channels field at 80), `chan` 12 + 12, `pakt` chunk header at 116 (body at 128:
    // packet count, valid frames, priming, remainder, then the varints at 152).
    const KUKI_CHANNELS: usize = 80;
    const PAKT_BODY: usize = 128;
    const PAKT_VALID_FRAMES: usize = PAKT_BODY + 8;
    const PAKT_SIZES: usize = PAKT_BODY + 24;

    #[test]
    fn caf_base_for_malformed_tests_is_valid() {
        let bytes = caf_at_rate(48_000.0, 48_000);
        assert_eq!(&bytes[116..120], b"pakt");
        assert_eq!(u32_at(&bytes, KUKI_CHANNELS), 1);
        assert_eq!(open_and_decode(&bytes), Ok(960));
    }

    #[test]
    fn caf_cookie_with_a_bad_channel_count_is_an_error() {
        for (channels, expected) in [(0u32, Code::DecodingError), (3, Code::UnsupportedFormat)] {
            let mut bytes = caf_at_rate(48_000.0, 48_000);
            bytes[KUKI_CHANNELS..KUKI_CHANNELS + 4].copy_from_slice(&channels.to_be_bytes());
            assert_eq!(
                open_and_decode(&bytes),
                Err(expected),
                "{channels} channels"
            );
        }
    }

    /// Offset of the first audio byte (after the `data` chunk header and edit count).
    fn payload_start(bytes: &[u8]) -> usize {
        bytes.windows(4).position(|w| w == b"data").unwrap() + 12 + 4
    }

    /// Packet sizes from the `pakt` of a `write_caf` file.
    fn packet_sizes(bytes: &[u8]) -> Vec<usize> {
        let count = u64_at(bytes, PAKT_BODY) as usize;
        let mut at = PAKT_SIZES;
        (0..count)
            .map(|_| varint(bytes, &mut at) as usize)
            .collect()
    }

    /// Frames a file decodes to when only `kept` of its 960-frame packets are there.
    fn kept_frames(kept: usize, valid: usize) -> usize {
        (kept * 960).saturating_sub(312).min(valid)
    }

    #[test]
    fn caf_truncated_files_decode_the_complete_packets() {
        let bytes = caf_at_rate(48_000.0, 48_000);
        let payload = payload_start(&bytes);
        let sizes = packet_sizes(&bytes);
        assert_eq!(sizes.len(), 2);
        for len in 0..bytes.len() {
            let result = open_and_decode(&bytes[..len]);
            if len < payload {
                // Cut before the audio: an error, or an empty file.
                match result {
                    Ok(frames) => assert_eq!(frames, 0, "{len}"),
                    Err(code) => assert!(
                        matches!(code, Code::UnsupportedFormat | Code::DecodingError),
                        "{len}: {code:?}"
                    ),
                }
                continue;
            }
            let available = len - payload;
            let kept = if available >= sizes[0] + sizes[1] {
                2
            } else if available >= sizes[0] {
                1
            } else {
                0
            };
            assert_eq!(result, Ok(kept_frames(kept, 960)), "{len}");
        }
    }

    #[test]
    fn caf_real_recording_cut_short_decodes_its_first_part() {
        // A 3 s tone cut at 60 %: it decodes the complete packets before the cut, finite and
        // loud, instead of failing.
        let tone = FrustbiteAudio::open_file(format!("{FIXTURES}tone.wav"), None)
            .unwrap()
            .decode()
            .unwrap();
        let bytes = encode_opus(tone, &settings(OpusApplication::Audio, Some(1), 32_000)).unwrap();
        let cut = &bytes[..bytes.len() * 6 / 10];
        let decoded = FrustbiteAudio::open_memory(cut, None)
            .unwrap()
            .decode()
            .unwrap();
        let frames = decoded.frames();
        assert!(frames > 48_000 && frames < 144_000, "{frames}");
        assert!(
            (frames + 312).is_multiple_of(960),
            "whole packets only: {frames}"
        );
        assert!(decoded.samples.iter().all(|s| s.is_finite()));
        assert!(rms(&decoded.samples) > 0.1);
        // The reported length agrees with what decodes.
        let info = FrustbiteAudio::open_memory(cut, None)
            .unwrap()
            .info()
            .unwrap();
        assert_eq!(info.total_frames as usize, frames);
    }

    /// `bytes` with the `data` chunk size set to -1 (unknown).
    fn with_unknown_data_size(mut bytes: Vec<u8>) -> Vec<u8> {
        let at = payload_start(&bytes) - 4 - 8;
        bytes[at..at + 8].copy_from_slice(&(-1i64).to_be_bytes());
        bytes
    }

    #[test]
    fn caf_unknown_data_size_decodes() {
        let bytes = with_unknown_data_size(caf_at_rate(48_000.0, 48_000));
        assert_eq!(open_and_decode(&bytes), Ok(960));
        // Cut short as well: the complete packets.
        let sizes = packet_sizes(&bytes);
        let cut = payload_start(&bytes) + sizes[0] + 1;
        assert_eq!(open_and_decode(&bytes[..cut]), Ok(kept_frames(1, 960)));
    }

    #[test]
    fn caf_packet_sizes_that_overrun_data_stop_at_the_data() {
        let mut bytes = caf_at_rate(48_000.0, 48_000);
        // Both packets are shorter than 128 bytes, so each size is one varint byte; claim the
        // largest one-byte size for both, more than `data` holds. Only packets that fit in
        // `data` are read: here the first.
        assert!(bytes[PAKT_SIZES] < 0x80 && bytes[PAKT_SIZES + 1] < 0x80);
        bytes[PAKT_SIZES] = 0x7F;
        bytes[PAKT_SIZES + 1] = 0x7F;
        assert_eq!(open_and_decode(&bytes), Ok(kept_frames(1, 960)));
    }

    #[test]
    fn caf_lying_frame_count_decodes_what_is_there() {
        // A header that claims far more frames than the packets hold: the length is what the
        // packets can hold, and decoding does not allocate for the claim.
        let mut bytes = caf_at_rate(48_000.0, 48_000);
        bytes[PAKT_VALID_FRAMES..PAKT_VALID_FRAMES + 8]
            .copy_from_slice(&(u64::MAX / 4).to_be_bytes());
        let audio = FrustbiteAudio::open_memory(&bytes, None).unwrap();
        // Two packets of 960 frames, less the 312-frame pre-skip.
        assert_eq!(audio.info().unwrap().total_frames, 2 * 960 - 312);
        let decoded = audio.decode().unwrap();
        assert_eq!(decoded.frames(), 2 * 960 - 312);
        assert!(
            decoded.samples.capacity() <= 1 << 16,
            "{}",
            decoded.samples.capacity()
        );
    }

    /// `bytes` (a `write_caf` file) with its `pakt` replaced by one listing `sizes` and
    /// claiming `valid` frames, and the `data` size set to `data_size`.
    fn with_pakt(bytes: &[u8], sizes: &[u8], valid: u64, data_size: i64) -> Vec<u8> {
        let mut out = bytes[..8].to_vec();
        for (kind, body) in chunks(bytes) {
            let body = match kind {
                b"pakt" => {
                    let mut pakt = (sizes.len() as u64).to_be_bytes().to_vec();
                    pakt.extend_from_slice(&valid.to_be_bytes());
                    pakt.extend_from_slice(&body[16..24]);
                    pakt.extend_from_slice(sizes);
                    pakt
                }
                _ => body.to_vec(),
            };
            out.extend_from_slice(kind);
            let size = if kind == b"data" {
                data_size
            } else {
                body.len() as i64
            };
            out.extend_from_slice(&size.to_be_bytes());
            out.extend_from_slice(&body);
        }
        out
    }

    #[test]
    fn caf_empty_packets_end_the_packet_list() {
        // An Opus packet is never empty. Listing many empty packets after the real ones must
        // not decode to concealment for each (a tiny file could otherwise grow to gigabytes).
        let bytes = caf_at_rate(48_000.0, 48_000);
        let real: Vec<u8> = packet_sizes(&bytes)
            .iter()
            .map(|&size| size as u8)
            .collect();
        let mut sizes = real.clone();
        sizes.extend(std::iter::repeat_n(0u8, 100_000));
        let data_size = (bytes.len() - payload_start(&bytes) + 4) as i64;
        for size in [data_size, -1] {
            let file = with_pakt(&bytes, &sizes, 96_000_000, size);
            let audio = FrustbiteAudio::open_memory(&file, None).unwrap();
            assert_eq!(audio.info().unwrap().total_frames, 2 * 960 - 312, "{size}");
            let decoded = audio.decode().unwrap();
            assert_eq!(decoded.frames(), 2 * 960 - 312, "{size}");
            assert!(decoded.samples.capacity() <= 1 << 16);
        }
        // Only empty packets: nothing to decode.
        let file = with_pakt(&bytes, &[0u8; 1000], 960_000, data_size);
        assert_eq!(open_and_decode(&file), Ok(0));
    }

    #[test]
    fn caf_unknown_size_with_a_short_packet_list_decodes_the_listed_packets() {
        // `data` holds two packets but the `pakt` lists one: the unlisted audio is dropped.
        let bytes = caf_at_rate(48_000.0, 48_000);
        let first = packet_sizes(&bytes)[0] as u8;
        let file = with_pakt(&bytes, &[first], 960, -1);
        let audio = FrustbiteAudio::open_memory(&file, None).unwrap();
        assert_eq!(
            audio.info().unwrap().total_frames,
            kept_frames(1, 960) as u64
        );
        assert_eq!(audio.decode().unwrap().frames(), kept_frames(1, 960));
    }

    #[test]
    fn caf_cut_just_before_data_is_empty() {
        let bytes = caf_at_rate(48_000.0, 48_000);
        let cut = &bytes[..payload_start(&bytes) - 16];
        let audio = FrustbiteAudio::open_memory(cut, None).unwrap();
        assert_eq!(audio.info().unwrap().total_frames, 0);
        assert_eq!(audio.decode().unwrap().frames(), 0);
    }

    #[test]
    fn caf_impossible_opus_description_is_a_decoding_error() {
        // `desc` frames per packet at byte 40 (header 8 + chunk header 12 + 20).
        let bytes = std::fs::read(format!("{FIXTURES}tone_apple_16k.caf")).unwrap();
        assert_eq!(u32_at(&bytes, 40), 320);
        for frames in [0u32, 5761, u32::MAX] {
            let mut file = bytes.clone();
            file[40..44].copy_from_slice(&frames.to_be_bytes());
            assert_eq!(
                FrustbiteAudio::open_memory(&file, None).err(),
                Some(Code::DecodingError),
                "{frames}"
            );
        }
        // Constant bytes per packet (byte 36) is not Opus either.
        let mut file = bytes.clone();
        file[36..40].copy_from_slice(&100u32.to_be_bytes());
        assert_eq!(
            FrustbiteAudio::open_memory(&file, None).err(),
            Some(Code::DecodingError)
        );
    }

    /// Cuts `bytes` at 30, 50, 70 and 90 % and checks each decodes whole packets, as long as
    /// `info` says, with real audio.
    fn check_cuts(name: &str, bytes: &[u8]) {
        for percent in [30, 50, 70, 90] {
            let cut = &bytes[..bytes.len() * percent / 100];
            let audio = FrustbiteAudio::open_memory(cut, None).unwrap();
            let total = audio.info().unwrap().total_frames as usize;
            let decoded = audio.decode().unwrap();
            assert_eq!(decoded.frames(), total, "{name} {percent} %");
            assert!(
                total > 0 && (total + 312).is_multiple_of(960),
                "{name} {percent} %: {total}"
            );
            assert!(rms(&decoded.samples) > 0.1, "{name} {percent} %");
        }
    }

    #[test]
    fn caf_cut_apple_fixtures_decode_their_first_part() {
        // Apple's files carry `info` and `free` chunks the view drops; the 16 kHz one also needs
        // the 48 kHz scaling of its packet table (320 frames per packet, 104 priming).
        for name in ["tone_apple.caf", "tone_apple_16k.caf"] {
            let bytes = std::fs::read(format!("{FIXTURES}{name}")).unwrap();
            // Every cut below falls inside `data`.
            assert!(payload_start(&bytes) < bytes.len() * 30 / 100, "{name}");
            check_cuts(name, &bytes);
        }
    }

    #[test]
    fn caf_cut_file_source_matches_memory() {
        let bytes = caf_at_rate(48_000.0, 48_000);
        let cut = &bytes[..payload_start(&bytes) + packet_sizes(&bytes)[0] + 3];
        let path = std::env::temp_dir().join(format!("frustbite-cut-{}.caf", std::process::id()));
        std::fs::write(&path, cut).unwrap();
        let from_file = FrustbiteAudio::open_file(path.to_str().unwrap(), None)
            .and_then(|audio| Ok((audio.info()?.total_frames, audio.decode()?.samples)));
        std::fs::remove_file(&path).unwrap();
        let memory = FrustbiteAudio::open_memory(cut, None).unwrap();
        let expected = (
            memory.info().unwrap().total_frames,
            memory.decode().unwrap().samples,
        );
        assert_eq!(from_file.unwrap(), expected);
        assert_eq!(expected.0, kept_frames(1, 960) as u64);
    }

    #[test]
    fn caf_consistent_files_are_served_unchanged() {
        // Apple's, iOS's and frustbite's own files need no repair: the view passes them through.
        use std::io::Read;
        for name in ["tone_apple.caf", "tone_apple_16k.caf", "ios_recorder.caf"] {
            let bytes = std::fs::read(format!("{FIXTURES}{name}")).unwrap();
            let mut out = Vec::new();
            crate::caf_view::view(Box::new(std::io::Cursor::new(bytes.clone())))
                .unwrap()
                .read_to_end(&mut out)
                .unwrap();
            assert_eq!(out, bytes, "{name}");
        }
        let ours = caf_at_rate(48_000.0, 48_000);
        let mut out = Vec::new();
        crate::caf_view::view(Box::new(std::io::Cursor::new(ours.clone())))
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, ours);
    }

    #[test]
    fn caf_reads_ios_recorder_fixture() {
        // Recorded by AVAudioRecorder on the iOS simulator (Opus, 48 kHz, mono, 2 s of the
        // simulator's silent input): no `chan` chunk, priming 0, a large `free` chunk before
        // `data`, and edit count 1.
        let audio = FrustbiteAudio::open_file(format!("{FIXTURES}ios_recorder.caf"), None).unwrap();
        let info = audio.info().unwrap();
        assert_eq!(info.container, FrustbiteContainer::Caf as u32);
        assert_eq!(info.codec, FrustbiteCodec::Opus as u32);
        assert_eq!((info.sample_rate, info.channels), (48_000, 1));
        // `afinfo ios_recorder.caf`: 100 packets, 96000 valid frames, no priming.
        assert_eq!(info.total_frames, 96_000);
        let decoded = audio.decode().unwrap();
        assert_eq!(decoded.frames(), 96_000);
        // The simulator's input is silent.
        assert!(decoded.samples.iter().all(|s| s.is_finite()));
        assert!(rms(&decoded.samples) < 0.01);
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    #[test]
    fn caf_reads_apple_fixture() {
        let audio = FrustbiteAudio::open_file(format!("{FIXTURES}tone_apple.caf"), None).unwrap();
        let info = audio.info().unwrap();
        assert_eq!(info.container, FrustbiteContainer::Caf as u32);
        assert_eq!(info.codec, FrustbiteCodec::Opus as u32);
        assert_eq!((info.sample_rate, info.channels), (48_000, 1));
        // `afinfo tone_apple.caf`: 144000 valid frames + 312 priming + 648 remainder.
        assert_eq!(info.total_frames, 144_000);
        let decoded = audio.decode().unwrap();
        assert_eq!(decoded.frames(), 144_000);
        // A mono mix of the 440 and 880 Hz tones; silence would be 0.
        assert!(rms(&decoded.samples) > 0.1);
    }
}
