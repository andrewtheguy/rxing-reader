use std::num::NonZeroUsize;

use anyhow::{Context, Result, ensure};

use crate::{
    Error,
    common::{
        Eci, SymbologyIdentifier,
        detect::{DecoderResult, StructuredAppendInfo},
    },
    image::LumaImage,
    pipeline::{self, Settings},
    qrcode::{ErrorCorrectionLevel, Mode},
};

/// Per-symbol output from the QR decode pipeline: payload bytes plus the
/// metadata extracted from the QR symbol (version, EC level, mask, the data
/// modes encountered, structured-append header when present, ECIs invoked,
/// and the symbology identifier the decoder produced).
#[derive(Debug, Clone)]
pub struct QrSymbol {
    pub bytes: Vec<u8>,
    pub version: u32,
    pub error_correction_level: ErrorCorrectionLevel,
    pub mask: u8,
    pub modes: Vec<Mode>,
    pub structured_append: Option<StructuredAppendInfo>,
    pub ecis: Vec<Eci>,
    pub symbology: SymbologyIdentifier,
}

impl QrSymbol {
    /// Move the metadata + payload out of a finished `DecoderResult`. Returns
    /// `None` when the result is invalid or missing required QR metadata
    /// (e.g. the EC level was never plumbed in).
    pub(crate) fn from_decoder_result(decoder_result: DecoderResult) -> Option<Self> {
        if !decoder_result.is_valid() {
            return None;
        }
        let version = decoder_result.version();
        let error_correction_level = decoder_result.error_correction_level()?;
        let mask = decoder_result.mask();
        let modes = decoder_result.modes().to_vec();
        let structured_append = decoder_result.structured_append();
        let content = decoder_result.into_content();
        let symbology = content.symbology;
        let ecis: Vec<Eci> = content
            .eci_positions
            .iter()
            .map(|(eci, _, _)| *eci)
            .collect();
        let bytes = content.into_bytes();
        Some(QrSymbol {
            bytes,
            version,
            error_correction_level,
            mask,
            modes,
            structured_append,
            ecis,
            symbology,
        })
    }
}

pub fn rgba_to_luma(rgba: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let expected = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .with_context(|| Error::invalid_argument("rgba_to_luma: image dimensions overflow"))?;
    ensure!(
        rgba.len() == expected,
        Error::invalid_argument(format!(
            "rgba length {} != width*height*4 ({})",
            rgba.len(),
            expected
        ))
    );
    Ok(rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| {
            // ITU-R BT.601 luma weights (rounded).
            let (r, g, b) = (r as u32, g as u32, b as u32);
            ((r * 299 + g * 587 + b * 114 + 500) / 1000) as u8
        })
        .collect())
}

/// Decode QR symbols from a luma image through the shared pyramid,
/// close-pass, binarizer, and optional-inversion pipeline. Returns one
/// [`QrSymbol`] per detected QR code, each carrying the payload bytes
/// alongside version/EC/mask/modes metadata.
pub fn decode_qr_codes_luma(
    luma: &[u8],
    width: usize,
    height: usize,
    try_harder: bool,
    try_invert: bool,
    use_hybrid_binarizer: bool,
    max_number_of_symbols: usize,
) -> Result<Vec<QrSymbol>> {
    let image = LumaImage::new(luma, width, height)?;
    let settings = Settings {
        try_harder,
        try_invert,
        hybrid_binarizer: use_hybrid_binarizer,
        max_symbols: NonZeroUsize::new(max_number_of_symbols),
    };
    Ok(pipeline::run(&image, &settings))
}

#[cfg(test)]
mod tests {
    use crate::{QrSymbol, common::detect::DecoderResult, qrcode::ErrorCorrectionLevel};

    #[test]
    fn rejects_invalid_decoder_result_even_when_format_metadata_exists() {
        let decoder_result = DecoderResult::default().with_format(1, ErrorCorrectionLevel::L, 0);

        assert!(QrSymbol::from_decoder_result(decoder_result).is_none());
    }
}
