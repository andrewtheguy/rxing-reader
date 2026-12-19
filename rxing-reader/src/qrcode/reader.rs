mod bitmatrix_parser;
mod decoder;

use std::num::NonZeroUsize;

use crate::{
    QrSymbol,
    bits::BitMatrix,
    detect::{FinderPattern, find_finder_patterns, group_finder_patterns, sample_symbol},
};

use self::decoder::decode;

/// Decodes every QR symbol found in `image`, stopping early once `max_symbols` were found.
pub(crate) fn decode_matrix(
    image: &BitMatrix,
    try_harder: bool,
    max_symbols: Option<NonZeroUsize>,
) -> Vec<QrSymbol> {
    let finder_patterns = find_finder_patterns(image, try_harder);

    let mut used: Vec<FinderPattern> = Vec::new();
    let mut symbols: Vec<QrSymbol> = Vec::new();

    for set in group_finder_patterns(finder_patterns) {
        let corners = [set.bottom_left, set.top_left, set.top_right];
        if corners.iter().any(|corner| used.contains(corner)) {
            continue;
        }

        let Some(modules) = sample_symbol(image, &set) else {
            continue;
        };
        let Some(symbol) = decode(&modules)
            .ok()
            .and_then(QrSymbol::from_decoder_result)
        else {
            continue;
        };
        used.extend(corners);
        symbols.push(symbol);

        if max_symbols.is_some_and(|max| symbols.len() >= max.get()) {
            break;
        }
    }

    symbols
}
