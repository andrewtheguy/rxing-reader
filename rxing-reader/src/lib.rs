mod binarize;
mod bits;
mod detect;
mod geometry;
mod image;
mod pipeline;
mod qr;
mod symbol;

use std::num::NonZeroUsize;

pub use image::{ImageError, LumaImage};
pub use qr::{Eci, ErrorCorrectionLevel, Mode};
pub use symbol::{AiFlag, QrSymbol, StructuredAppend, SymbologyIdentifier};

/// Converts RGBA pixels to luma.
///
/// # Errors
///
/// Returns an error if `rgba` does not hold four bytes for each of `width * height` pixels.
pub fn rgba_to_luma(rgba: &[u8], width: usize, height: usize) -> Result<Vec<u8>, ImageError> {
    LumaImage::from_rgba(rgba, width, height).map(|image| image.data().to_vec())
}

/// Decodes the QR symbols in a luma image.
///
/// # Errors
///
/// Returns an error if `luma` does not hold one byte for each of `width * height` pixels.
pub fn decode_qr_codes_luma(
    luma: &[u8],
    width: usize,
    height: usize,
    try_harder: bool,
    try_invert: bool,
    use_hybrid_binarizer: bool,
    max_number_of_symbols: usize,
) -> Result<Vec<QrSymbol>, ImageError> {
    let image = LumaImage::new(luma, width, height)?;
    let settings = pipeline::Settings {
        try_harder,
        try_invert,
        hybrid_binarizer: use_hybrid_binarizer,
        max_symbols: NonZeroUsize::new(max_number_of_symbols),
    };
    Ok(pipeline::run(&image, &settings))
}
