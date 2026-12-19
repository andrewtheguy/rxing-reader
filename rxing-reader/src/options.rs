//! How to look for symbols.

use std::num::NonZeroUsize;

/// How an image is turned into black and white before symbols are looked for.
///
/// The two fail on different images, so one can stand in for the other: see
/// [`DecodeOptions::binarizer_fallback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Binarizer {
    /// Thresholds that follow the local brightness. Copes with shadows and gradients;
    /// can fail on stylized symbols with coloured or low-contrast parts.
    #[default]
    Hybrid,
    /// One threshold for the whole image, from its histogram. Faster; fails when the
    /// lighting is uneven.
    GlobalHistogram,
}

impl Binarizer {
    /// The binarizer that is not this one.
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Hybrid => Self::GlobalHistogram,
            Self::GlobalHistogram => Self::Hybrid,
        }
    }
}

/// How [`decode`](crate::decode) looks for symbols.
///
/// The default is a single fast pass with the hybrid binarizer that reports every symbol.
/// Options are set by chaining:
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use rxing_reader::{Binarizer, DecodeOptions};
///
/// let options = DecodeOptions::default()
///     .try_harder(true)
///     .binarizer(Binarizer::GlobalHistogram)
///     .max_symbols(NonZeroUsize::new(1));
/// assert!(options.try_harder && !options.try_invert);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct DecodeOptions {
    /// Spend more time: scan the image more densely, and when nothing is found, retry after
    /// closing small gaps in the dark areas and at a third, a ninth, ... of the resolution.
    pub try_harder: bool,
    /// When nothing is found, retry with black and white swapped, for light symbols on a
    /// dark background.
    pub try_invert: bool,
    /// The binarizer to use.
    pub binarizer: Binarizer,
    /// When nothing is found, retry everything with the other binarizer.
    pub binarizer_fallback: bool,
    /// Stop after this many symbols. `None` reports every symbol found; one lets a search
    /// end with the first hit.
    pub max_symbols: Option<NonZeroUsize>,
}

impl DecodeOptions {
    /// Sets [`try_harder`](Self::try_harder).
    #[must_use]
    pub const fn try_harder(mut self, try_harder: bool) -> Self {
        self.try_harder = try_harder;
        self
    }

    /// Sets [`try_invert`](Self::try_invert).
    #[must_use]
    pub const fn try_invert(mut self, try_invert: bool) -> Self {
        self.try_invert = try_invert;
        self
    }

    /// Sets [`binarizer`](Self::binarizer).
    #[must_use]
    pub const fn binarizer(mut self, binarizer: Binarizer) -> Self {
        self.binarizer = binarizer;
        self
    }

    /// Sets [`binarizer_fallback`](Self::binarizer_fallback).
    #[must_use]
    pub const fn binarizer_fallback(mut self, binarizer_fallback: bool) -> Self {
        self.binarizer_fallback = binarizer_fallback;
        self
    }

    /// Sets [`max_symbols`](Self::max_symbols).
    #[must_use]
    pub const fn max_symbols(mut self, max_symbols: Option<NonZeroUsize>) -> Self {
        self.max_symbols = max_symbols;
        self
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use super::{Binarizer, DecodeOptions};

    #[test]
    fn default_is_one_fast_pass_for_every_symbol() {
        let options = DecodeOptions::default();
        assert!(!options.try_harder);
        assert!(!options.try_invert);
        assert_eq!(options.binarizer, Binarizer::Hybrid);
        assert!(!options.binarizer_fallback);
        assert_eq!(options.max_symbols, None);
    }

    #[test]
    fn setters_change_one_option_each() {
        let default = DecodeOptions::default();
        assert_eq!(
            default.try_harder(true),
            DecodeOptions {
                try_harder: true,
                ..default
            }
        );
        assert_eq!(
            default.try_invert(true),
            DecodeOptions {
                try_invert: true,
                ..default
            }
        );
        assert_eq!(
            default.binarizer(Binarizer::GlobalHistogram),
            DecodeOptions {
                binarizer: Binarizer::GlobalHistogram,
                ..default
            }
        );
        assert_eq!(
            default.binarizer_fallback(true),
            DecodeOptions {
                binarizer_fallback: true,
                ..default
            }
        );
        let one = NonZeroUsize::new(1);
        assert_eq!(
            default.max_symbols(one),
            DecodeOptions {
                max_symbols: one,
                ..default
            }
        );
        // and can be undone
        let all = default
            .try_harder(true)
            .try_invert(true)
            .binarizer_fallback(true)
            .max_symbols(one);
        let none = all
            .try_harder(false)
            .try_invert(false)
            .binarizer_fallback(false)
            .max_symbols(None);
        assert_eq!(none, default);
    }

    #[test]
    fn each_binarizer_is_the_other_of_the_other() {
        assert_eq!(Binarizer::Hybrid.other(), Binarizer::GlobalHistogram);
        assert_eq!(Binarizer::GlobalHistogram.other(), Binarizer::Hybrid);
    }
}
