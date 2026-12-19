//! Reads QR codes from images.
//!
//! The crate takes a greyscale image and returns the content of every QR symbol it finds,
//! along with how each was encoded. It reads symbols of all forty versions, at any rotation,
//! mirrored or inverted; it does not read Micro QR or rMQR symbols and it does not write
//! symbols.
//!
//! ```
//! use rxing_reader::{DecodeOptions, LumaImage, decode};
//!
//! // one byte a pixel, row by row; RGBA pixels go through `LumaImage::from_rgba`
//! let (width, height) = (64, 48);
//! let pixels = vec![255_u8; width * height];
//! let image = LumaImage::new(&pixels, width, height)?;
//!
//! let symbols = decode(&image, &DecodeOptions::default().try_harder(true));
//! assert!(symbols.is_empty(), "a blank image holds no symbol");
//! for symbol in &symbols {
//!     println!("version {}: {:?}", symbol.version, symbol.bytes);
//! }
//! # Ok::<(), rxing_reader::ImageError>(())
//! ```
//!
//! The content of a symbol is reported as bytes: the crate does not convert text between
//! character sets. [`QrSymbol::ecis`] says which character sets a symbol declares.
//!
//! This is a fork of [rxing](https://github.com/rxing-core/rxing), itself a port of ZXing
//! and zxing-cpp, cut down to reading QR codes.

// The unit tests compare coordinates that are exact by construction.
#![cfg_attr(test, allow(clippy::float_cmp))]

mod binarize;
mod bits;
mod detect;
mod geometry;
mod image;
mod options;
mod pipeline;
mod qr;
mod symbol;

pub use image::{ImageError, LumaImage};
pub use options::{Binarizer, DecodeOptions};
pub use qr::{Eci, ErrorCorrectionLevel, Mode};
pub use symbol::{AiFlag, QrSymbol, StructuredAppend, SymbologyIdentifier};

/// Finds and decodes the QR symbols in an image.
///
/// The symbols come in the order they were found; an image without a readable symbol gives
/// an empty vector. Several attempts may be made, depending on the options: the first one
/// that finds anything decides the result.
///
/// An image with a side of more than 16 777 216 pixels is not searched, at its full
/// resolution at least: with [`DecodeOptions::try_harder`], it still is at reduced ones.
#[must_use]
pub fn decode(image: &LumaImage<'_>, options: &DecodeOptions) -> Vec<QrSymbol> {
    pipeline::run(image, options)
}
