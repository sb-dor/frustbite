//! Output settings and the encode dispatch: decoded audio to WAV, FLAC or Opus bytes.

use crate::decode::Decoded;
use crate::error::FrustbiteErrorCode as Code;
use crate::wav::{self, FrustbiteWavFormat};
use serde::Deserialize;

/// Opus encoder tuning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusApplication {
    /// Speech.
    Voip,
    /// Music and general audio.
    Audio,
}

/// Container an Opus stream is written into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusContainer {
    Ogg,
    Caf,
}

/// Settings for Opus output. Opus is always encoded at 48 kHz with 20 ms frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpusSettings {
    pub application: OpusApplication,
    /// Output channels (1 or 2); `None` keeps the source layout.
    pub channels: Option<u32>,
    /// Target bitrate in bits per second, 6000..=510000.
    pub bitrate: u32,
    pub container: OpusContainer,
    /// Encoder complexity, 0..=10.
    pub complexity: u32,
    pub vbr: bool,
}

/// The requested output format and its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Wav(FrustbiteWavFormat),
    Flac { level: u32, bits: u32 },
    Opus(OpusSettings),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: String,
    sample: Option<String>,
    level: Option<u32>,
    bits: Option<u32>,
    application: Option<String>,
    // `null` and a missing field both mean "keep the source layout".
    channels: Option<u32>,
    bitrate: Option<u32>,
    container: Option<String>,
    complexity: Option<u32>,
    vbr: Option<bool>,
}

/// Parses the JSON output description; missing fields take their defaults, unknown formats
/// and out-of-range values fail with `InvalidParameter`.
pub fn parse_output(json: &[u8]) -> Result<Output, Code> {
    let raw: Raw = serde_json::from_slice(json).map_err(|_| Code::InvalidParameter)?;
    match raw.format.as_str() {
        "wav" => Ok(Output::Wav(match raw.sample.as_deref() {
            None | Some("pcm16") => FrustbiteWavFormat::Pcm16,
            Some("pcm24") => FrustbiteWavFormat::Pcm24,
            Some("float32") => FrustbiteWavFormat::Float32,
            Some(_) => return Err(Code::InvalidParameter),
        })),
        "flac" => {
            let level = raw.level.unwrap_or(5);
            let bits = raw.bits.unwrap_or(16);
            if level > 8 || (bits != 16 && bits != 24) {
                return Err(Code::InvalidParameter);
            }
            Ok(Output::Flac { level, bits })
        }
        "opus" => {
            let application = match raw.application.as_deref() {
                None | Some("audio") => OpusApplication::Audio,
                Some("voip") => OpusApplication::Voip,
                Some(_) => return Err(Code::InvalidParameter),
            };
            let container = match raw.container.as_deref() {
                None | Some("ogg") => OpusContainer::Ogg,
                Some("caf") => OpusContainer::Caf,
                Some(_) => return Err(Code::InvalidParameter),
            };
            let bitrate = raw.bitrate.unwrap_or(96_000);
            let complexity = raw.complexity.unwrap_or(10);
            if !(6_000..=510_000).contains(&bitrate)
                || complexity > 10
                || !matches!(raw.channels, None | Some(1) | Some(2))
            {
                return Err(Code::InvalidParameter);
            }
            Ok(Output::Opus(OpusSettings {
                application,
                channels: raw.channels,
                bitrate,
                container,
                complexity,
                vbr: raw.vbr.unwrap_or(true),
            }))
        }
        _ => Err(Code::InvalidParameter),
    }
}

/// Encodes `pcm` in the requested output format. A format that this build lacks, or that is
/// not implemented yet, fails with `UnsupportedFormat`.
pub fn encode(pcm: Decoded, output: &Output) -> Result<Vec<u8>, Code> {
    match output {
        Output::Wav(format) => wav::encode(&pcm, *format),
        #[cfg(feature = "flac")]
        Output::Flac { level, bits } => crate::flac_enc::encode_flac(&pcm, *level, *bits),
        #[cfg(not(feature = "flac"))]
        Output::Flac { .. } => Err(Code::UnsupportedFormat),
        #[cfg(feature = "opus")]
        Output::Opus(settings) => crate::opus_enc::encode_opus(pcm, settings),
        #[cfg(not(feature = "opus"))]
        Output::Opus(_) => Err(Code::UnsupportedFormat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_output_defaults_and_errors() {
        assert_eq!(
            parse_output(br#"{"format":"flac"}"#),
            Ok(Output::Flac { level: 5, bits: 16 })
        );
        assert_eq!(
            parse_output(br#"{"format":"opus"}"#),
            Ok(Output::Opus(OpusSettings {
                application: OpusApplication::Audio,
                channels: None,
                bitrate: 96_000,
                container: OpusContainer::Ogg,
                complexity: 10,
                vbr: true,
            }))
        );
        assert_eq!(
            parse_output(br#"{"format":"opus","application":"voip","channels":1,"bitrate":24000,"container":"caf","complexity":3,"vbr":false}"#),
            Ok(Output::Opus(OpusSettings {
                application: OpusApplication::Voip,
                channels: Some(1),
                bitrate: 24_000,
                container: OpusContainer::Caf,
                complexity: 3,
                vbr: false,
            }))
        );
        assert_eq!(
            parse_output(br#"{"format":"wav","sample":"pcm24"}"#),
            Ok(Output::Wav(FrustbiteWavFormat::Pcm24))
        );
        for bad in [
            &br#"{"format":"flac","level":9}"#[..],
            br#"{"format":"flac","bits":20}"#,
            br#"{"format":"opus","bitrate":5000}"#,
            br#"{"format":"opus","bitrate":510001}"#,
            br#"{"format":"opus","complexity":11}"#,
            br#"{"format":"opus","channels":3}"#,
            br#"{"format":"wav","sample":"pcm8"}"#,
            br#"{"format":"mp3"}"#,
            b"not json",
        ] {
            assert_eq!(
                parse_output(bad),
                Err(Code::InvalidParameter),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn encode_wav_matches_wav_encode() {
        let pcm = Decoded {
            samples: vec![0.0, 0.5, -0.5, 1.0],
            sample_rate: 44_100,
            channels: 2,
        };
        let expected = wav::encode(&pcm, FrustbiteWavFormat::Pcm24).unwrap();
        assert_eq!(
            encode(pcm, &Output::Wav(FrustbiteWavFormat::Pcm24)),
            Ok(expected)
        );
    }

    #[cfg(not(feature = "flac"))]
    #[test]
    fn flac_disabled_is_unsupported() {
        let pcm = Decoded {
            samples: vec![0.0],
            sample_rate: 44_100,
            channels: 1,
        };
        assert_eq!(
            encode(pcm, &Output::Flac { level: 5, bits: 16 }),
            Err(Code::UnsupportedFormat)
        );
    }

    #[cfg(not(feature = "opus"))]
    #[test]
    fn opus_disabled_is_unsupported() {
        let pcm = Decoded {
            samples: vec![0.0],
            sample_rate: 48_000,
            channels: 1,
        };
        let settings = match parse_output(br#"{"format":"opus"}"#) {
            Ok(Output::Opus(s)) => s,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            encode(pcm, &Output::Opus(settings)),
            Err(Code::UnsupportedFormat)
        );
    }
}
