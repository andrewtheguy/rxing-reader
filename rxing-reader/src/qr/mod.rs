//! Decoding the modules of a QR symbol: format and version, codewords, error correction and
//! the bit stream they hold.

mod bitstream;
mod codewords;
mod ec_level;
mod eci;
mod format;
mod mode;
mod reed_solomon;
mod version;
mod version_table;

pub use ec_level::ErrorCorrectionLevel;
pub use eci::Eci;
pub use mode::Mode;
pub(crate) use version::Version;

use crate::{bits::BitMatrix, symbol::QrSymbol};

/// Why the modules of a symbol could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// No version has this number of modules.
    InvalidSize,
    /// Both copies of the format information are damaged beyond repair.
    FormatInformation,
    /// A block has more errors than its error correction codewords can make up for.
    TooManyErrors,
    /// The bit stream ends in the middle of a segment.
    UnexpectedEnd,
    /// A mode indicator that no mode is assigned to.
    UnknownMode,
    /// A Hanzi segment in a character subset other than GB 2312.
    UnsupportedHanziSubset,
    /// A group of digits whose value has more digits than the group.
    InvalidDigits,
    /// A value that stands for no alphanumeric character.
    InvalidAlphanumeric,
    /// An ECI designator that is malformed or out of range.
    InvalidEci,
    /// An FNC1 marker that follows data or another FNC1 marker.
    MisplacedFnc1,
    /// A structured append header that follows data, an FNC1 marker, an ECI designator or
    /// another such header.
    MisplacedStructuredAppend,
    /// A structured append header whose position lies beyond the end of its sequence.
    InvalidStructuredAppend,
    /// An application indicator that is neither two digits nor a letter.
    InvalidApplicationIndicator,
}

/// Decodes a symbol from its modules, as sampled from an image.
pub(crate) fn decode(modules: &BitMatrix) -> Result<QrSymbol, DecodeError> {
    let version = Version::for_modules(modules).ok_or(DecodeError::InvalidSize)?;
    let format =
        codewords::read_format_information(modules).ok_or(DecodeError::FormatInformation)?;

    let layout = version.blocks(format.error_correction_level);
    let raw = codewords::read_codewords(modules, version, format);
    let blocks = codewords::deinterleave(&raw, layout).ok_or(DecodeError::InvalidSize)?;

    let mut data = Vec::with_capacity(layout.data_codewords());
    for mut block in blocks {
        reed_solomon::correct(&mut block.codewords, block.data_codewords)
            .map_err(|reed_solomon::TooManyErrors| DecodeError::TooManyErrors)?;
        data.extend_from_slice(&block.codewords[..block.data_codewords]);
    }

    let content = bitstream::decode(&data, version.number())?;
    Ok(QrSymbol {
        bytes: content.bytes,
        version: version.number(),
        error_correction_level: format.error_correction_level,
        mask: format.data_mask.reference(),
        modes: content.modes,
        structured_append: content.structured_append,
        ecis: content.ecis,
        symbology: content.symbology,
    })
}

#[cfg(test)]
mod tests {
    use super::{DecodeError, ErrorCorrectionLevel, Mode, decode};
    use crate::{
        bits::BitMatrix,
        detect::test_images::{symbol_modules, transposed},
    };

    #[test]
    fn decodes_the_modules_of_real_symbols() {
        for version in [1, 2, 6, 7, 10, 20, 27, 40] {
            let modules = symbol_modules(version, b"Decoding");
            let symbol = decode(&modules).expect("a symbol");
            assert_eq!(symbol.bytes, b"Decoding", "version {version}");
            assert_eq!(i16::from(symbol.version), version);
            assert_eq!(symbol.error_correction_level, ErrorCorrectionLevel::L);
            assert_eq!(symbol.modes, [Mode::Byte]);
            assert!(symbol.mask < 8);
            assert_eq!(symbol.symbology.to_string(), "]Q1");
        }
    }

    #[test]
    fn decodes_mirrored_symbols() {
        for version in [1, 5, 9] {
            let modules = symbol_modules(version, b"Mirrored");
            let upright = decode(&modules).expect("a symbol");
            assert_eq!(decode(&transposed(&modules)), Ok(upright));
        }
    }

    #[test]
    fn damage_within_the_error_correction_capacity_is_repaired() {
        // version 5 at level L has one block with 26 error correction codewords: thirteen
        // damaged codewords are the limit
        let modules = symbol_modules(5, b"Damaged, but only slightly");
        let intact = decode(&modules).expect("a symbol");

        // codewords fill the columns from the right; each of these blots hits a few
        let mut damaged = modules.clone();
        for row in [10, 14, 20, 26] {
            let was_dark = damaged.get(36, row);
            damaged.assign(36, row, !was_dark);
        }
        assert_eq!(decode(&damaged), Ok(intact));

        let mut ruined = modules.clone();
        ruined.set_region(9, 9, 28, 19);
        assert_eq!(decode(&ruined), Err(DecodeError::TooManyErrors));
    }

    #[test]
    fn modules_of_no_valid_size_are_rejected() {
        for (width, height) in [(0, 0), (20, 20), (22, 22), (21, 25), (181, 181)] {
            let modules = BitMatrix::new(width, height);
            assert_eq!(decode(&modules), Err(DecodeError::InvalidSize));
        }
    }

    #[test]
    fn unreadable_format_information_is_rejected() {
        let modules = symbol_modules(2, b"format");
        // the fifteen modules of each copy, in the order of their bits
        let first = (0..6)
            .map(|x| (x, 8))
            .chain([(7, 8), (8, 8), (8, 7)])
            .chain((0..6).rev().map(|y| (8, y)));
        let second = (18..25)
            .rev()
            .map(|y| (8, y))
            .chain((17..25).map(|x| (x, 8)));
        let copies: Vec<(usize, (usize, usize))> =
            first.enumerate().chain(second.enumerate()).collect();

        // most arbitrary bit patterns are close enough to a format word to pass for one,
        // but not all
        let mut unreadable = 0;
        for bits in (0..0x8000_u32).step_by(7) {
            let mut damaged = modules.clone();
            for &(index, (x, y)) in &copies {
                damaged.assign(x, y, bits >> (14 - index) & 1 == 1);
            }
            match decode(&damaged) {
                Err(DecodeError::FormatInformation) => unreadable += 1,
                // read with the wrong mask or level, the codewords make no sense
                Err(DecodeError::TooManyErrors) => {}
                other => {
                    let symbol = other.expect("the format information that was there");
                    assert_eq!(symbol.bytes, b"format");
                }
            }
        }
        assert!(unreadable > 0);
    }

    #[test]
    fn blank_modules_are_no_symbol_but_no_cause_for_alarm() {
        // nothing but light or dark modules reads as format information that was never
        // masked; what the codewords hold then is anyone's guess
        for version in [1_u8, 7, 40] {
            let dimension = 17 + 4 * usize::from(version);
            let light = BitMatrix::new(dimension, dimension);
            let mut dark = light.clone();
            dark.invert();
            for modules in [light, dark] {
                if let Ok(symbol) = decode(&modules) {
                    assert_eq!(symbol.version, version);
                }
            }
        }
    }
}
