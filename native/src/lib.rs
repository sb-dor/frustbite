//! Frustbite native audio engine: C ABI consumed by the Dart package.

#[cfg(feature = "opus")]
mod caf;
#[cfg(feature = "opus")]
mod caf_tags;
#[cfg(feature = "opus")]
mod caf_view;
mod codecs;
pub mod decode;
pub mod edit;
pub mod encode;
pub mod error;
pub mod ffi;
#[cfg(feature = "flac")]
mod flac_enc;
#[cfg(feature = "opus")]
mod opus;
#[cfg(feature = "opus")]
mod opus_enc;
pub mod probe;
pub mod silence;
mod source;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "called by the tag writing exports, which land next"
    )
)]
mod tag_write;
mod tags;
#[cfg(target_arch = "wasm32")]
mod wasm_alloc;
pub mod wav;
pub mod waveform;
