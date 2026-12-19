//! The decoding pipeline: image → black-and-white matrix → located symbols → decoded content.

use crate::{
    binarize,
    bits::BitMatrix,
    detect::{
        FinderPattern, MAX_IMAGE_SIDE, find_finder_patterns, group_finder_patterns, sample_symbol,
    },
    image::LumaImage,
    options::{Binarizer, DecodeOptions},
    qr,
    symbol::QrSymbol,
};

/// Images whose longer side exceeds this are also tried at reduced resolution.
const DOWNSCALE_THRESHOLD: usize = 500;
/// Factor by which each further resolution level is reduced.
const DOWNSCALE_FACTOR: usize = 3;

/// Decodes the symbols in `image`, with the other binarizer if that is enabled and the
/// chosen one finds nothing.
pub(crate) fn run(image: &LumaImage<'_>, options: &DecodeOptions) -> Vec<QrSymbol> {
    let symbols = run_with(image, options, options.binarizer);
    if !symbols.is_empty() || !options.binarizer_fallback {
        return symbols;
    }
    run_with(image, options, options.binarizer.other())
}

/// Decodes the symbols in `image`. The first attempt that finds anything wins.
fn run_with(image: &LumaImage<'_>, options: &DecodeOptions, binarizer: Binarizer) -> Vec<QrSymbol> {
    if !options.try_harder {
        let Some(mut matrix) = binarized(image, binarizer) else {
            return Vec::new();
        };
        return scan(&mut matrix, options);
    }

    let mut downscaled: Option<LumaImage<'static>> = None;
    loop {
        let layer = downscaled.as_ref().unwrap_or(image);
        if let Some(mut matrix) = binarized(layer, binarizer) {
            let symbols = scan(&mut matrix, options);
            if !symbols.is_empty() {
                return symbols;
            }
            binarize::close(&mut matrix);
            let symbols = scan(&mut matrix, options);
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

/// Turns `image` into black and white, unless it has too little contrast or is larger than
/// the detector searches: such a matrix would only be built to be turned down.
fn binarized(image: &LumaImage<'_>, binarizer: Binarizer) -> Option<BitMatrix> {
    if image.width().max(image.height()) > MAX_IMAGE_SIDE {
        return None;
    }
    match binarizer {
        Binarizer::Hybrid => binarize::hybrid(image),
        Binarizer::GlobalHistogram => binarize::global_histogram(image),
    }
}

/// Decodes the symbols in `matrix`, also trying its inverse if that is enabled and nothing
/// was found. The matrix is handed back as it was.
fn scan(matrix: &mut BitMatrix, options: &DecodeOptions) -> Vec<QrSymbol> {
    let symbols = decode_matrix(matrix, options);
    if !symbols.is_empty() || !options.try_invert {
        return symbols;
    }
    matrix.invert();
    let symbols = decode_matrix(matrix, options);
    matrix.invert();
    symbols
}

/// Decodes every symbol found in `matrix`, stopping early once enough were found.
///
/// Every set of three finder patterns that could be the corners of a symbol is tried, the
/// likeliest first; a finder pattern belongs to at most one decoded symbol.
fn decode_matrix(matrix: &BitMatrix, options: &DecodeOptions) -> Vec<QrSymbol> {
    let finder_patterns = find_finder_patterns(matrix, options.try_harder);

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

        if options
            .max_symbols
            .is_some_and(|max| symbols.len() >= max.get())
        {
            break;
        }
    }
    symbols
}

#[cfg(test)]
mod tests {
    use super::{Binarizer, LumaImage, MAX_IMAGE_SIDE, binarized};

    /// An image whose left half is dark and whose right half is light.
    fn halves(width: usize, height: usize) -> LumaImage<'static> {
        let mut row = vec![255; width];
        row[..width / 2].fill(0);
        LumaImage::new(row.repeat(height), width, height)
            .expect("as many pixels as the dimensions call for")
    }

    #[test]
    fn layers_too_large_to_search_are_not_binarized() {
        for binarizer in [Binarizer::Hybrid, Binarizer::GlobalHistogram] {
            // three pixels across are enough contrast for either binarizer
            assert!(binarized(&halves(3, 64), binarizer).is_some());
            assert!(binarized(&halves(MAX_IMAGE_SIDE, 1), binarizer).is_some());
            assert!(binarized(&halves(MAX_IMAGE_SIDE + 1, 1), binarizer).is_none());
            assert!(binarized(&halves(3, MAX_IMAGE_SIDE + 1), binarizer).is_none());
        }
    }
}
