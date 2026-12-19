mod bitmatrix_parser;
mod decoder;
mod detector;

use std::num::NonZeroUsize;

use crate::{QrSymbol, bits::BitMatrix, common::detect::ConcentricPattern};

use self::{
    decoder::decode,
    detector::{find_finder_patterns, generate_finder_pattern_sets, sample_qr},
};

/// Decodes every QR symbol found in `image`, stopping early once `max_symbols` were found.
pub(crate) fn decode_matrix(
    image: &BitMatrix,
    try_harder: bool,
    max_symbols: Option<NonZeroUsize>,
) -> Vec<QrSymbol> {
    let mut finder_patterns = find_finder_patterns(image, try_harder);

    let mut used: Vec<ConcentricPattern> = Vec::new();
    let mut symbols: Vec<QrSymbol> = Vec::new();

    for set in generate_finder_pattern_sets(&mut finder_patterns) {
        if used.contains(&set.bl) || used.contains(&set.tl) || used.contains(&set.tr) {
            continue;
        }

        let Ok(sampled) = sample_qr(image, &set) else {
            continue;
        };
        let Some(symbol) = decode(sampled.bits())
            .ok()
            .and_then(QrSymbol::from_decoder_result)
        else {
            continue;
        };
        used.extend([set.bl, set.tl, set.tr]);
        symbols.push(symbol);

        if max_symbols.is_some_and(|max| symbols.len() >= max.get()) {
            break;
        }
    }

    symbols
}
