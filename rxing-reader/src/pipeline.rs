//! The decoding pipeline: image → black-and-white matrix → located symbols → decoded content.

use std::num::NonZeroUsize;

use crate::{
    binarize,
    bits::BitMatrix,
    detect::{FinderPattern, find_finder_patterns, group_finder_patterns, sample_symbol},
    image::LumaImage,
    qr,
    symbol::QrSymbol,
};

/// Images whose longer side exceeds this are also tried at reduced resolution.
const DOWNSCALE_THRESHOLD: usize = 500;
/// Factor by which each further resolution level is reduced.
const DOWNSCALE_FACTOR: usize = 3;

pub(crate) struct Settings {
    /// Spend more time: scan more densely, retry after a morphological closing, and retry at
    /// reduced resolutions.
    pub(crate) try_harder: bool,
    /// Retry with black and white swapped when nothing was found.
    pub(crate) try_invert: bool,
    /// Binarize with local thresholds rather than a single global one.
    pub(crate) hybrid_binarizer: bool,
    /// Stop after this many symbols.
    pub(crate) max_symbols: Option<NonZeroUsize>,
}

/// Decodes the symbols in `image`. The first attempt that finds anything wins.
pub(crate) fn run(image: &LumaImage<'_>, settings: &Settings) -> Vec<QrSymbol> {
    if !settings.try_harder {
        return binarized(image, settings)
            .map(|mut matrix| scan(&mut matrix, settings))
            .unwrap_or_default();
    }

    let mut downscaled: Option<LumaImage<'static>> = None;
    loop {
        let layer = downscaled.as_ref().unwrap_or(image);
        if let Some(mut matrix) = binarized(layer, settings) {
            let symbols = scan(&mut matrix, settings);
            if !symbols.is_empty() {
                return symbols;
            }
            binarize::close(&mut matrix);
            let symbols = scan(&mut matrix, settings);
            if !symbols.is_empty() {
                return symbols;
            }
        }

        let (longer, shorter) = (
            layer.width().max(layer.height()),
            layer.width().min(layer.height()),
        );
        if longer <= DOWNSCALE_THRESHOLD || shorter < DOWNSCALE_FACTOR {
            return Vec::new();
        }
        downscaled = Some(layer.downscaled(DOWNSCALE_FACTOR));
    }
}

fn binarized(image: &LumaImage<'_>, settings: &Settings) -> Option<BitMatrix> {
    if settings.hybrid_binarizer {
        binarize::hybrid(image)
    } else {
        binarize::global_histogram(image)
    }
}

/// Decodes the symbols in `matrix`, also trying its inverse if that is enabled and nothing
/// was found. The matrix is handed back as it was.
fn scan(matrix: &mut BitMatrix, settings: &Settings) -> Vec<QrSymbol> {
    let symbols = decode_matrix(matrix, settings);
    if !symbols.is_empty() || !settings.try_invert {
        return symbols;
    }
    matrix.invert();
    let symbols = decode_matrix(matrix, settings);
    matrix.invert();
    symbols
}

/// Decodes every symbol found in `matrix`, stopping early once enough were found.
///
/// Every set of three finder patterns that could be the corners of a symbol is tried, the
/// likeliest first; a finder pattern belongs to at most one decoded symbol.
fn decode_matrix(matrix: &BitMatrix, settings: &Settings) -> Vec<QrSymbol> {
    let finder_patterns = find_finder_patterns(matrix, settings.try_harder);

    let mut used: Vec<FinderPattern> = Vec::new();
    let mut symbols = Vec::new();
    for set in group_finder_patterns(finder_patterns) {
        let corners = [set.bottom_left, set.top_left, set.top_right];
        if corners.iter().any(|corner| used.contains(corner)) {
            continue;
        }
        let Some(symbol) =
            sample_symbol(matrix, &set).and_then(|modules| qr::decode(&modules).ok())
        else {
            continue;
        };
        used.extend(corners);
        symbols.push(symbol);

        if settings
            .max_symbols
            .is_some_and(|max| symbols.len() >= max.get())
        {
            break;
        }
    }
    symbols
}
