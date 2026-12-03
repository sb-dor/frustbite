/// Audio library for Dart and Flutter, backed by a Rust core.
library;

export 'src/audio_enums.dart'
    show AudioCodec, AudioContainer, WavFormat, WaveformMode;
export 'src/audio_output.dart'
    show
        AudioOutput,
        FlacBitDepth,
        FlacOutput,
        OpusApplication,
        OpusContainer,
        OpusOutput,
        WavOutput;
export 'src/audio_info.dart' show AudioInfo;
export 'src/audio_pcm.dart' show AudioPcm;
export 'src/audio_tags.dart' show AudioCover, AudioTags;
export 'src/enums.dart' show FrustbiteErrorCode;
export 'src/frustbite_base.dart' show AudioEdit, Frustbite;
export 'src/frustbite_exception.dart'
    show
        DecodingException,
        EncodingException,
        FrustbiteException,
        FrustbiteIoException,
        InvalidParameterException,
        InvalidPathException,
        UnknownFrustbiteException,
        UnsupportedFormatException;
export 'src/silence_range.dart' show SilenceRange;
export 'src/waveform.dart' show Waveform;
