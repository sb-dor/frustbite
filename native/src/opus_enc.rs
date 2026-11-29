//! Opus encoding: interleaved f32 to Opus packets, written into an Ogg stream or a CAF file.

use crate::decode::Decoded;
use crate::encode::{OpusApplication, OpusContainer, OpusSettings};
use crate::error::FrustbiteErrorCode as Code;

/// Opus packets ready for a container. Every packet holds 960 samples at 48 kHz.
pub struct OpusPackets {
    pub channels: u32,
    /// Samples the decoder drops from the start.
    pub pre_skip: u16,
    /// Samples of real audio per channel, after the pre-skip; the rest is padding.
    pub valid_frames: u64,
    pub packets: Vec<Vec<u8>>,
}

/// Samples per packet: 20 ms at 48 kHz.
pub(crate) const FRAME: usize = 960;
pub(crate) const RATE: u32 = 48_000;

/// Encodes `pcm` as 20 ms Opus packets at 48 kHz.
///
/// The target channel count is `settings.channels`, else 1 for voice and the source layout
/// for music; more than two fails with `UnsupportedFormat`, and so does stereo from a source
/// with more than two channels (mono mixes any source down). The audio is resampled to 48 kHz,
/// then zero-padded at the end so the last packet is full and the pre-skip is covered.
pub fn encode_opus_packets(mut pcm: Decoded, settings: &OpusSettings) -> Result<OpusPackets, Code> {
    let target = settings.channels.unwrap_or(match settings.application {
        OpusApplication::Voip => 1,
        OpusApplication::Audio => pcm.channels,
    });
    if target == 0 || target > 2 || (target == 2 && pcm.channels > 2) {
        return Err(Code::UnsupportedFormat);
    }
    if pcm.channels == 0 || pcm.sample_rate == 0 {
        return Err(Code::InvalidParameter);
    }
    let channels = target as usize;
    pcm.set_channels(channels);
    // The resampler may be one frame off the exact rounded length; Opus output is defined to
    // be `round(frames * 48000 / rate)` long.
    let expected = (pcm.frames() as u128 * u128::from(RATE) + u128::from(pcm.sample_rate) / 2)
        / u128::from(pcm.sample_rate);
    pcm.resample(RATE)?;
    pcm.samples.resize(expected as usize * channels, 0.0);

    let application = match settings.application {
        OpusApplication::Voip => opus_pure::Application::Voip,
        OpusApplication::Audio => opus_pure::Application::Audio,
    };
    let mut encoder = opus_pure::OpusEncoder::new(RATE as i32, channels, application)
        .map_err(|_| Code::EncodingError)?;
    encoder.bitrate_bps = i32::try_from(settings.bitrate).map_err(|_| Code::InvalidParameter)?;
    encoder.complexity = settings.complexity as i32;
    if !settings.vbr {
        encoder.rate_control = opus_pure::RateControl::Cbr;
    }
    let pre_skip = u16::try_from(encoder.lookahead()).map_err(|_| Code::EncodingError)?;

    let valid_frames = pcm.frames();
    let total = valid_frames + usize::from(pre_skip);
    let packet_count = total.div_ceil(FRAME);
    // The encoder reads whole frames: pad the tail with silence.
    pcm.samples.resize(packet_count * FRAME * channels, 0.0);
    let mut packets = Vec::with_capacity(packet_count);
    let mut buf = vec![0u8; opus_pure::MAX_PACKET_BYTES];
    for block in pcm.samples.chunks_exact(FRAME * channels) {
        let n = encoder
            .encode(block, FRAME, &mut buf)
            .map_err(|_| Code::EncodingError)?;
        packets.push(buf[..n].to_vec());
    }
    Ok(OpusPackets {
        channels: target,
        pre_skip,
        valid_frames: valid_frames as u64,
        packets,
    })
}

/// Writes `packets` as an Ogg Opus stream (vendor string `frustbite`). The last packet's
/// duration is trimmed so the final granule is `pre_skip + valid_frames`, and a decoder
/// returns exactly `valid_frames` samples.
pub fn write_ogg(packets: &OpusPackets) -> Result<Vec<u8>, Code> {
    let mut head =
        opus_pure::OpusHead::new(packets.channels as u8, RATE).map_err(|_| Code::EncodingError)?;
    head.pre_skip = packets.pre_skip;
    let tags = opus_pure::OpusTags {
        vendor: "frustbite".to_string(),
        comments: Vec::new(),
    };
    let mut writer = opus_pure::OggOpusWriter::with_tags(Vec::new(), head, tags)
        .map_err(|_| Code::EncodingError)?;
    let total = u64::from(packets.pre_skip) + packets.valid_frames;
    let last = packets.packets.len().saturating_sub(1);
    for (i, packet) in packets.packets.iter().enumerate() {
        if i == last {
            let duration = total - (FRAME * last) as u64;
            writer
                .write_packet_with_duration(packet, duration as u32)
                .map_err(|_| Code::EncodingError)?;
        } else {
            writer
                .write_packet_with_duration(packet, FRAME as u32)
                .map_err(|_| Code::EncodingError)?;
        }
    }
    writer.finish().map_err(|_| Code::EncodingError)
}

/// Encodes `pcm` as Opus in the container `settings` asks for.
pub fn encode_opus(pcm: Decoded, settings: &OpusSettings) -> Result<Vec<u8>, Code> {
    let packets = encode_opus_packets(pcm, settings)?;
    match settings.container {
        OpusContainer::Ogg => write_ogg(&packets),
        OpusContainer::Caf => Ok(crate::caf::write_caf(&packets)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::FrustbiteAudio;

    fn voice() -> OpusSettings {
        OpusSettings {
            application: OpusApplication::Voip,
            channels: Some(1),
            bitrate: 24_000,
            container: OpusContainer::Ogg,
            complexity: 10,
            vbr: true,
        }
    }

    fn music() -> OpusSettings {
        OpusSettings {
            application: OpusApplication::Audio,
            channels: None,
            bitrate: 96_000,
            container: OpusContainer::Ogg,
            complexity: 10,
            vbr: true,
        }
    }

    fn sine(frames: usize, channels: u32, rate: u32) -> Decoded {
        let mut samples = Vec::with_capacity(frames * channels as usize);
        for i in 0..frames {
            for c in 0..channels {
                let t = i as f64 / f64::from(rate);
                let x = (t * 440.0 * (1.0 + f64::from(c)) * std::f64::consts::TAU).sin() * 0.5;
                samples.push(x as f32);
            }
        }
        Decoded {
            samples,
            sample_rate: rate,
            channels,
        }
    }

    /// A 100 Hz to 1 kHz logarithmic sweep with a slow amplitude envelope, speech-like.
    fn sweep(frames: usize, channels: u32) -> Decoded {
        let rate = 48_000.0f64;
        let secs = frames as f64 / rate;
        let (f0, f1) = (100.0f64, 1_000.0f64);
        let k = (f1 / f0).ln() / secs;
        let mut samples = Vec::with_capacity(frames * channels as usize);
        for i in 0..frames {
            let t = i as f64 / rate;
            let phase = std::f64::consts::TAU * f0 * ((k * t).exp() - 1.0) / k;
            let env = 0.6 + 0.4 * (std::f64::consts::TAU * 3.0 * t).sin();
            let x = (phase.sin() * env * 0.5) as f32;
            samples.extend(std::iter::repeat_n(x, channels as usize));
        }
        Decoded {
            samples,
            sample_rate: 48_000,
            channels,
        }
    }

    fn tone_wav() -> Decoded {
        let bytes = include_bytes!("../../packages/frustbite/test/fixtures/tone.wav");
        FrustbiteAudio::open_memory(bytes, None)
            .unwrap()
            .decode()
            .unwrap()
    }

    fn reopen(bytes: &[u8]) -> (Decoded, u64) {
        let audio = FrustbiteAudio::open_memory(bytes, None).unwrap();
        let frames = audio.info().unwrap().total_frames;
        (audio.decode().unwrap(), frames)
    }

    /// SNR in dB of `decoded` against `reference` at the best alignment within +-`max_lag`
    /// frames, with that lag. Opus is perceptual, so the lag matters; the caller checks it.
    fn snr_db(reference: &Decoded, decoded: &Decoded, max_lag: i64) -> (f64, i64) {
        assert_eq!(reference.samples.len(), decoded.samples.len());
        let ch = reference.channels as usize;
        let n = reference.frames() as i64;
        let mut best = (f64::NEG_INFINITY, 0);
        for lag in -max_lag..=max_lag {
            let (mut signal, mut noise) = (0.0f64, 0.0f64);
            for i in 0..n {
                let j = i + lag;
                for c in 0..ch {
                    let a = f64::from(reference.samples[i as usize * ch + c]);
                    let b = if (0..n).contains(&j) {
                        f64::from(decoded.samples[j as usize * ch + c])
                    } else {
                        0.0
                    };
                    signal += a * a;
                    noise += (a - b) * (a - b);
                }
            }
            let snr = 10.0 * (signal / noise.max(1e-30)).log10();
            if snr > best.0 {
                best = (snr, lag);
            }
        }
        best
    }

    #[test]
    fn ogg_voice_decodes_to_source_length() {
        let pcm = sine(48_000, 1, 48_000);
        let (back, frames) = reopen(&encode_opus(pcm, &voice()).unwrap());
        assert_eq!(frames, 48_000);
        assert_eq!(back.channels, 1);
        assert_eq!(back.sample_rate, 48_000);
        assert_eq!(back.frames(), 48_000);
    }

    #[test]
    fn ogg_music_keeps_stereo_and_length() {
        let pcm = sine(48_000, 2, 48_000);
        let (back, frames) = reopen(&encode_opus(pcm, &music()).unwrap());
        assert_eq!(frames, 48_000);
        assert_eq!(back.channels, 2);
        assert_eq!(back.frames(), 48_000);
    }

    #[test]
    fn ogg_resamples_44100() {
        let pcm = sine(44_100, 2, 44_100);
        let expected = (44_100u64 * 48_000 + 22_050) / 44_100;
        assert_eq!(expected, 48_000);
        let (back, frames) = reopen(&encode_opus(pcm, &music()).unwrap());
        assert_eq!(frames, expected);
        assert_eq!(back.frames() as u64, expected);
        assert_eq!(back.sample_rate, 48_000);
    }

    /// Each floor is the SNR measured when the test was written, minus 3 dB. The 24 kbps
    /// voice cases are far lower than the 96 kbps music cases: SILK does not preserve the
    /// waveform, and a pure sweep is hard for it (it aligns at lag -1 instead of 0).
    #[test]
    fn ogg_snr_floor() {
        let tone = tone_wav();
        let mut tone48 = Decoded {
            samples: tone.samples.clone(),
            sample_rate: tone.sample_rate,
            channels: tone.channels,
        };
        tone48.resample(48_000).unwrap();
        let cases: [(&str, Decoded, OpusSettings, f64); 4] = [
            // Measured 8.50 dB.
            ("sweep 24k mono", sweep(96_000, 1), voice(), 5.5),
            (
                "sweep 96k stereo",
                sweep(96_000, 2),
                OpusSettings {
                    bitrate: 96_000,
                    ..music()
                },
                // Measured 43.88 dB.
                40.8,
            ),
            // Measured 17.86 dB.
            ("tone 24k mono", tone48.clone(), voice(), 14.8),
            // Measured 43.22 dB.
            ("tone 96k stereo", tone48, music(), 40.2),
        ];
        for (name, pcm, settings, floor) in cases {
            let mut reference = Decoded {
                samples: pcm.samples.clone(),
                sample_rate: pcm.sample_rate,
                channels: pcm.channels,
            };
            reference.set_channels(settings.channels.unwrap_or(pcm.channels) as usize);
            let (back, _) = reopen(&encode_opus(pcm, &settings).unwrap());
            let (snr, lag) = snr_db(&reference, &back, 8);
            assert!(lag.abs() <= 1, "{name}: lag {lag}");
            assert!(snr >= floor, "{name}: {snr:.2} dB < {floor}");
        }
    }

    #[test]
    fn ogg_short_and_empty() {
        let (back, frames) = reopen(&encode_opus(sine(100, 1, 48_000), &voice()).unwrap());
        assert_eq!((frames, back.frames()), (100, 100));
        let (back, frames) = reopen(&encode_opus(sine(0, 1, 48_000), &voice()).unwrap());
        assert_eq!((frames, back.frames()), (0, 0));
    }

    #[test]
    fn opus_more_than_two_channels() {
        let pcm = || sine(4_800, 6, 48_000);
        assert_eq!(
            encode_opus(pcm(), &music()).err(),
            Some(Code::UnsupportedFormat)
        );
        let stereo = OpusSettings {
            channels: Some(2),
            ..music()
        };
        assert_eq!(
            encode_opus(pcm(), &stereo).err(),
            Some(Code::UnsupportedFormat)
        );
        let mono = OpusSettings {
            channels: Some(1),
            ..music()
        };
        let (back, frames) = reopen(&encode_opus(pcm(), &mono).unwrap());
        assert_eq!((back.channels, frames), (1, 4_800));
        assert_eq!(back.frames(), 4_800);
    }

    #[test]
    fn ogg_bitrate_is_respected() {
        let settings = OpusSettings {
            bitrate: 64_000,
            vbr: false,
            ..music()
        };
        let bytes = encode_opus(sine(480_000, 2, 48_000), &settings).unwrap();
        let expected = 64_000.0 / 8.0 * 10.0;
        let ratio = bytes.len() as f64 / expected;
        assert!((0.85..=1.15).contains(&ratio), "{} bytes", bytes.len());
    }
}
