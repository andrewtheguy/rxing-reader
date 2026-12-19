//! Reading the codewords of a symbol out of its modules, and splitting them into the blocks
//! that error correction works on.

use crate::bits::BitMatrix;

use super::{
    format::FormatInformation,
    version::{EcBlocks, Version},
};

/// Reads both copies of the format information from the modules of a symbol.
///
/// The symbol must be at least 21 modules wide and high.
pub(super) fn read_format_information(modules: &BitMatrix) -> Option<FormatInformation> {
    let dimension = modules.height();
    let word = |positions: &mut dyn Iterator<Item = (usize, usize)>| {
        positions.fold(0_u16, |bits, (x, y)| {
            (bits << 1) | u16::from(modules.get(x, y))
        })
    };

    // around the top-left finder pattern, skipping the timing patterns
    let primary = word(
        &mut (0..6)
            .map(|x| (x, 8))
            .chain([(7, 8), (8, 8), (8, 7)])
            .chain((0..6).rev().map(|y| (8, y))),
    );
    // up the column beside the bottom-left finder pattern, then along the row below the
    // top-right one
    let secondary = word(
        &mut (dimension - 8..dimension)
            .rev()
            .map(|y| (8, y))
            .chain((dimension - 8..dimension).map(|x| (x, 8))),
    );

    FormatInformation::decode(primary, secondary)
}

/// Reads the codewords of a symbol of `version` from its modules, undoing the data mask.
///
/// The codewords run in columns two modules wide, from the bottom-right corner upwards and
/// then alternately down and up, right to left, around the function patterns.
pub(super) fn read_codewords(
    modules: &BitMatrix,
    version: &Version,
    format: &FormatInformation,
) -> Vec<u8> {
    let dimension = version.dimension();
    let function_modules = version.function_modules();
    let module = |x: usize, y: usize| {
        let dark = if format.mirrored {
            modules.get(y, x)
        } else {
            modules.get(x, y)
        };
        dark != format.data_mask.is_masked(x, y)
    };

    let mut codewords = Vec::with_capacity(version.total_codewords());
    let mut codeword = 0_u8;
    let mut bits = 0_u32;
    let mut upwards = true;
    // the right-hand column of each pair; the vertical timing pattern shifts those left of it
    let pairs = (8..dimension)
        .step_by(2)
        .rev()
        .chain((1..6).step_by(2).rev());
    for right in pairs {
        for step in 0..dimension {
            let y = if upwards { dimension - 1 - step } else { step };
            for x in [right, right - 1] {
                if function_modules.get(x, y) {
                    continue;
                }
                codeword = (codeword << 1) | u8::from(module(x, y));
                bits += 1;
                if bits.is_multiple_of(8) {
                    codewords.push(std::mem::take(&mut codeword));
                }
            }
        }
        upwards = !upwards;
    }
    codewords
}

/// One error correction block: its data codewords followed by its error correction
/// codewords.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Block {
    pub(super) codewords: Vec<u8>,
    pub(super) data_codewords: usize,
}

/// Splits the codewords of a symbol, as read, into its error correction blocks.
///
/// The blocks are interleaved: first come the first data codewords of every block, then the
/// second ones and so on, the long blocks contributing their extra codeword at the end;
/// the error correction codewords follow in the same manner.
///
/// Returns `None` if there are not exactly as many codewords as the blocks hold.
pub(super) fn deinterleave(codewords: &[u8], layout: &EcBlocks) -> Option<Vec<Block>> {
    if codewords.len() != layout.total_codewords() {
        return None;
    }
    let short_data = layout.short_data_codewords();
    let mut blocks: Vec<Block> = (0..layout.count())
        .map(|index| {
            let data_codewords = short_data + usize::from(index >= layout.short_count());
            Block {
                codewords: Vec::with_capacity(data_codewords + layout.ec_codewords()),
                data_codewords,
            }
        })
        .collect();

    let mut codewords = codewords.iter().copied();
    let mut deal = |blocks: &mut [Block], rounds: usize| {
        for _ in 0..rounds {
            for (block, codeword) in blocks.iter_mut().zip(&mut codewords) {
                block.codewords.push(codeword);
            }
        }
    };
    deal(&mut blocks, short_data);
    deal(&mut blocks[layout.short_count()..], 1);
    deal(&mut blocks, layout.ec_codewords());
    Some(blocks)
}

#[cfg(test)]
mod tests {
    use super::{Block, deinterleave, read_codewords, read_format_information};
    use crate::{
        bits::BitMatrix,
        detect::test_images::{symbol_modules, transposed},
        qr::{
            ErrorCorrectionLevel,
            format::{DataMask, FormatInformation},
            version::{Version, blocks},
        },
    };

    fn version(number: u8) -> &'static Version {
        Version::for_number(number).expect("a version")
    }

    #[test]
    fn format_information_is_read_from_a_real_symbol() {
        for number in [1_u8, 2, 7, 22, 40] {
            let modules = symbol_modules(i16::from(number), b"format");
            let format = read_format_information(&modules).expect("format information");
            assert_eq!(format.error_correction_level, ErrorCorrectionLevel::L);
            assert!(!format.mirrored);

            let mirrored = read_format_information(&transposed(&modules)).expect("the same");
            assert_eq!(
                mirrored,
                FormatInformation {
                    mirrored: true,
                    ..format
                }
            );
        }
    }

    #[test]
    fn format_information_survives_the_loss_of_one_copy() {
        let modules = symbol_modules(3, b"format");
        let intact = read_format_information(&modules).expect("format information");
        let dimension = modules.width();

        let mut without_first = modules.clone();
        without_first.set_region(0, 8, 9, 1);
        without_first.set_region(8, 0, 1, 9);
        assert_eq!(read_format_information(&without_first), Some(intact));

        let mut without_second = modules.clone();
        without_second.set_region(dimension - 8, 8, 8, 1);
        without_second.set_region(8, dimension - 8, 1, 8);
        assert_eq!(read_format_information(&without_second), Some(intact));
    }

    #[test]
    fn every_version_yields_all_its_codewords() {
        let format = FormatInformation {
            error_correction_level: ErrorCorrectionLevel::M,
            data_mask: DataMask::Pattern001,
            mirrored: false,
        };
        for number in 1..=40 {
            let version = version(number);
            let blank = BitMatrix::new(version.dimension(), version.dimension());
            let codewords = read_codewords(&blank, version, &format);
            assert_eq!(
                codewords.len(),
                version.total_codewords(),
                "version {number}"
            );
        }
    }

    #[test]
    fn codewords_start_in_the_bottom_right_corner() {
        let version = version(1);
        let unmasked = |mirrored| FormatInformation {
            error_correction_level: ErrorCorrectionLevel::L,
            // inverts the modules of even rows
            data_mask: DataMask::Pattern001,
            mirrored,
        };
        // the first codeword zigzags up the last two columns: (20, 20), (19, 20), (20, 19),
        // (19, 19), ...
        let mut modules = BitMatrix::new(21, 21);
        modules.set(20, 20);
        modules.set(19, 19);
        modules.set(20, 17);
        let codewords = read_codewords(&modules, version, &unmasked(false));
        // the modules of rows 20 and 18 are inverted by the mask
        assert_eq!(codewords[0], 0b0101_1110);
        // the second codeword continues upwards from row 16, which is inverted too
        assert_eq!(codewords[1], 0b1100_1100);

        // read as mirrored, the same symbol gives the same codewords
        let mirrored = read_codewords(&transposed(&modules), version, &unmasked(true));
        assert_eq!(mirrored, codewords);
    }

    #[test]
    fn codewords_of_a_real_symbol_hold_its_data() {
        // version 1 at level L, byte mode: indicator 0100, count 00000101, then the bytes
        let data = b"hello";
        let modules = symbol_modules(1, data);
        let format = read_format_information(&modules).expect("format information");
        let codewords = read_codewords(&modules, version(1), &format);
        assert_eq!(codewords.len(), 26);
        assert_eq!(codewords[0], 0b0100_0000);
        assert_eq!(codewords[1] >> 4, 0b0101);
        for (index, &byte) in data.iter().enumerate() {
            let read = (codewords[index + 1] << 4) | (codewords[index + 2] >> 4);
            assert_eq!(read, byte, "byte {index}");
        }
    }

    #[test]
    fn blocks_of_equal_length_take_turns() {
        // two blocks of three data and two error correction codewords
        let layout = blocks(2, 2, 3, 0);
        let codewords = [1, 11, 2, 12, 3, 13, 91, 81, 92, 82];
        assert_eq!(
            deinterleave(&codewords, &layout),
            Some(vec![
                Block {
                    codewords: vec![1, 2, 3, 91, 92],
                    data_codewords: 3
                },
                Block {
                    codewords: vec![11, 12, 13, 81, 82],
                    data_codewords: 3
                },
            ])
        );
    }

    #[test]
    fn long_blocks_get_their_extra_codeword_last() {
        // one block of two and two blocks of three data codewords, one for error correction
        let layout = blocks(1, 1, 2, 2);
        let codewords = [1, 11, 21, 2, 12, 22, 13, 23, 91, 81, 71];
        assert_eq!(
            deinterleave(&codewords, &layout),
            Some(vec![
                Block {
                    codewords: vec![1, 2, 91],
                    data_codewords: 2
                },
                Block {
                    codewords: vec![11, 12, 13, 81],
                    data_codewords: 3
                },
                Block {
                    codewords: vec![21, 22, 23, 71],
                    data_codewords: 3
                },
            ])
        );
    }

    #[test]
    fn blocks_of_every_version_take_all_codewords() {
        for number in 1..=40 {
            let version = version(number);
            let codewords: Vec<u8> = (0..version.total_codewords())
                .map(|index| u8::try_from(index % 251).expect("below 251"))
                .collect();
            for level in [
                ErrorCorrectionLevel::L,
                ErrorCorrectionLevel::M,
                ErrorCorrectionLevel::Q,
                ErrorCorrectionLevel::H,
            ] {
                let layout = version.blocks(level);
                let blocks = deinterleave(&codewords, layout).expect("the right length");
                assert_eq!(blocks.len(), layout.count());
                for (index, block) in blocks.iter().enumerate() {
                    let long = usize::from(index >= layout.short_count());
                    assert_eq!(block.data_codewords, layout.short_data_codewords() + long);
                    assert_eq!(
                        block.codewords.len(),
                        block.data_codewords + layout.ec_codewords()
                    );
                    // the first codeword of block n is the nth codeword of the symbol
                    assert_eq!(block.codewords[0], codewords[index]);
                }
                let total: usize = blocks.iter().map(|block| block.codewords.len()).sum();
                assert_eq!(total, codewords.len());
            }
        }
    }

    #[test]
    fn wrong_number_of_codewords_is_rejected() {
        let layout = blocks(2, 2, 3, 0);
        assert_eq!(deinterleave(&[0; 9], &layout), None);
        assert_eq!(deinterleave(&[0; 11], &layout), None);
        assert_eq!(deinterleave(&[], &layout), None);
        assert!(deinterleave(&[0; 10], &layout).is_some());
    }
}
