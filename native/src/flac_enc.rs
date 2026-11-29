//! FLAC writing: interleaved f32 to a FLAC byte buffer.

use crate::decode::Decoded;
use crate::error::FrustbiteErrorCode as Code;
use crate::wav::quantize;

/// Encodes `pcm` as FLAC at compression `level` (0..=8) and `bits` (16 or 24) per sample.
///
/// Samples are quantized and clamped like integer WAV, so a FLAC read back at its depth is
/// sample-exact. Fails with `InvalidParameter` for 0 or more than 8 channels, a zero sample
/// rate (or one above 655 350 Hz), a level above 8 or a depth other than 16 or 24.
pub fn encode_flac(pcm: &Decoded, level: u32, bits: u32) -> Result<Vec<u8>, Code> {
    if pcm.channels == 0 || pcm.channels > 8 || pcm.sample_rate == 0 || level > 8 {
        return Err(Code::InvalidParameter);
    }
    // FLAC's STREAMINFO holds 20 bits of rate, and libflac-rs writes code 0 above 655 350 Hz.
    if pcm.sample_rate > 655_350 {
        return Err(Code::InvalidParameter);
    }
    if bits != 16 && bits != 24 {
        return Err(Code::InvalidParameter);
    }
    let samples: Vec<i32> = pcm.samples.iter().map(|&x| quantize(x, bits)).collect();
    let config = libflac_rs::EncoderConfig::new(pcm.channels, bits, pcm.sample_rate)
        .with_compression_level(level);
    std::panic::catch_unwind(|| libflac_rs::Encoder::new(config).encode(&samples))
        .map_err(|_| Code::EncodingError)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::FrustbiteAudio;

    fn sine(frames: usize, channels: u32, rate: u32, bits: u32) -> Decoded {
        let scale = f64::from(1u32 << (bits - 1));
        let mut samples = Vec::with_capacity(frames * channels as usize);
        for i in 0..frames {
            for c in 0..channels {
                let t = i as f64 / f64::from(rate);
                let x = (t * 440.0 * (1.0 + f64::from(c)) * std::f64::consts::TAU).sin() * 0.8;
                samples.push(((x * scale).round() / scale) as f32);
            }
        }
        Decoded {
            samples,
            sample_rate: rate,
            channels,
        }
    }

    fn reopen(bytes: &[u8]) -> (Decoded, u64) {
        let audio = FrustbiteAudio::open_memory(bytes, None).unwrap();
        let frames = audio.info().unwrap().total_frames;
        (audio.decode().unwrap(), frames)
    }

    fn expected(pcm: &Decoded, bits: u32) -> Vec<f32> {
        let divisor = (1u32 << (bits - 1)) as f32;
        pcm.samples
            .iter()
            .map(|&x| quantize(x, bits) as f32 / divisor)
            .collect()
    }

    #[test]
    fn flac_round_trip_is_sample_exact_16_bit() {
        let pcm = sine(10_000, 2, 44_100, 16);
        let (back, frames) = reopen(&encode_flac(&pcm, 5, 16).unwrap());
        assert_eq!(frames, 10_000);
        assert_eq!(back.samples, expected(&pcm, 16));
    }

    #[test]
    fn flac_sample_rate_limit() {
        let ok = sine(2_000, 1, 655_350, 16);
        let (back, _) = reopen(&encode_flac(&ok, 5, 16).unwrap());
        assert_eq!(back.sample_rate, 655_350);
        let too_high = sine(2_000, 1, 655_351, 16);
        assert_eq!(
            encode_flac(&too_high, 5, 16).err(),
            Some(Code::InvalidParameter)
        );
    }

    #[test]
    fn flac_round_trip_is_sample_exact_24_bit() {
        let pcm = sine(10_000, 1, 48_000, 24);
        let (back, _) = reopen(&encode_flac(&pcm, 5, 24).unwrap());
        assert_eq!(back.samples, expected(&pcm, 24));
    }

    #[test]
    fn flac_rates_and_channels() {
        for (rate, channels) in [
            (8_000, 1),
            (96_000, 1),
            (192_000, 1),
            (48_000, 3),
            (48_000, 8),
        ] {
            let pcm = sine(2_000, channels, rate, 16);
            let (back, frames) = reopen(&encode_flac(&pcm, 5, 16).unwrap());
            assert_eq!((back.sample_rate, back.channels), (rate, channels));
            assert_eq!(frames, 2_000);
            assert_eq!(back.samples, expected(&pcm, 16), "{rate} Hz x{channels}");
        }
    }

    #[test]
    fn flac_clamps_out_of_range() {
        let pcm = Decoded {
            samples: vec![1.5, -1.5],
            sample_rate: 44_100,
            channels: 1,
        };
        let (back, _) = reopen(&encode_flac(&pcm, 5, 16).unwrap());
        assert_eq!(back.samples, vec![32_767.0 / 32_768.0, -1.0]);
    }

    // Symphonia 0.6.1 cannot open a FLAC without audio frames (its reader syncs to the first
    // frame while opening and fails at the end of the stream), so a 0-frame file is checked
    // at the byte level: marker, STREAMINFO with 0 total samples, no frames.
    #[test]
    fn flac_empty_source() {
        let pcm = Decoded {
            samples: vec![],
            sample_rate: 44_100,
            channels: 2,
        };
        let bytes = encode_flac(&pcm, 5, 16).unwrap();
        assert_eq!(&bytes[..4], b"fLaC");
        // STREAMINFO: 34-byte block; total samples is the low 36 bits of bytes 13..18 of it.
        assert_eq!(bytes[4] & 0x7f, 0);
        let info = &bytes[8..42];
        let total = (u64::from(info[13] & 0x0f) << 32)
            | u64::from(u32::from_be_bytes(info[14..18].try_into().unwrap()));
        assert_eq!(total, 0);
    }

    #[test]
    fn flac_levels_are_lossless() {
        let pcm = sine(10_000, 2, 44_100, 16);
        let (reference, _) = reopen(&encode_flac(&pcm, 5, 16).unwrap());
        for level in [0, 8] {
            let (back, _) = reopen(&encode_flac(&pcm, level, 16).unwrap());
            assert_eq!(back.samples, reference.samples, "level {level}");
        }
    }

    #[test]
    fn flac_rejects_bad_parameters() {
        let pcm = sine(10, 1, 44_100, 16);
        assert_eq!(encode_flac(&pcm, 9, 16), Err(Code::InvalidParameter));
        assert_eq!(encode_flac(&pcm, 5, 20), Err(Code::InvalidParameter));
        let wide = sine(10, 9, 44_100, 16);
        assert_eq!(encode_flac(&wide, 5, 16), Err(Code::InvalidParameter));
    }
}
