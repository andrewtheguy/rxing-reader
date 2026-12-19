//! Symbol versions: the size of a symbol and how its codewords are laid out.

use crate::bits::BitMatrix;

use super::{ErrorCorrectionLevel, version_table::VERSIONS};

/// One of the forty sizes a QR symbol comes in.
#[derive(Debug)]
pub(crate) struct Version {
    number: u8,
    alignment_centers: &'static [u8],
    /// Indexed by [`ErrorCorrectionLevel::index`].
    blocks: [EcBlocks; 4],
}

/// How the codewords of a symbol are split into error correction blocks.
///
/// All blocks carry the same number of error correction codewords. The blocks are of at most
/// two lengths: the long ones, which come last, hold one data codeword more than the short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EcBlocks {
    ec_codewords: u8,
    short_blocks: u8,
    short_data: u8,
    long_blocks: u8,
}

/// A table row: `ec_codewords` error correction codewords in each block, `short_blocks`
/// blocks of `short_data` data codewords and `long_blocks` blocks of one more.
pub(super) const fn blocks(
    ec_codewords: u8,
    short_blocks: u8,
    short_data: u8,
    long_blocks: u8,
) -> EcBlocks {
    EcBlocks {
        ec_codewords,
        short_blocks,
        short_data,
        long_blocks,
    }
}

/// A table entry: the version number, where its alignment patterns are centred, and its
/// error correction blocks at the levels L, M, Q and H.
pub(super) const fn version(
    number: u8,
    alignment_centers: &'static [u8],
    blocks: [EcBlocks; 4],
) -> Version {
    Version {
        number,
        alignment_centers,
        blocks,
    }
}

impl EcBlocks {
    /// The number of error correction codewords in every block.
    pub(crate) fn ec_codewords(&self) -> usize {
        usize::from(self.ec_codewords)
    }

    /// The number of blocks.
    pub(crate) fn count(&self) -> usize {
        usize::from(self.short_blocks) + usize::from(self.long_blocks)
    }

    /// The number of short blocks, which come before the long ones.
    pub(crate) fn short_count(&self) -> usize {
        usize::from(self.short_blocks)
    }

    /// The number of data codewords in a short block; a long block has one more.
    pub(crate) fn short_data_codewords(&self) -> usize {
        usize::from(self.short_data)
    }

    /// The number of data codewords in all blocks together.
    pub(crate) fn data_codewords(&self) -> usize {
        self.count() * self.short_data_codewords() + usize::from(self.long_blocks)
    }

    /// The number of codewords in all blocks together.
    pub(crate) fn total_codewords(&self) -> usize {
        self.data_codewords() + self.count() * self.ec_codewords()
    }
}

/// The version information of versions 7 to 40: the version number in six bits followed by
/// twelve bits of error correction.
const VERSION_INFORMATION: [u32; 34] = [
    0x07C94, 0x085BC, 0x09A99, 0x0A4D3, 0x0BBF6, 0x0C762, 0x0D847, 0x0E60D, 0x0F928, 0x10B78,
    0x1145D, 0x12A17, 0x13532, 0x149A6, 0x15683, 0x168C9, 0x177EC, 0x18EC4, 0x191E1, 0x1AFAB,
    0x1B08E, 0x1CC1A, 0x1D33F, 0x1ED75, 0x1F250, 0x209D5, 0x216F0, 0x228BA, 0x2379F, 0x24B0B,
    0x2542E, 0x26A64, 0x27541, 0x28C69,
];

/// The most bit errors a copy of the version information may have and still be trusted.
const MAX_VERSION_INFORMATION_ERRORS: u32 = 3;

impl Version {
    /// The first version whose symbols carry version information.
    pub(crate) const FIRST_WITH_INFORMATION: u8 = 7;

    /// The version with this number, from 1 to 40.
    pub(crate) fn for_number(number: u8) -> Option<&'static Self> {
        VERSIONS.get(usize::from(number).checked_sub(1)?)
    }

    /// The version whose symbols are `dimension` modules wide and high.
    pub(crate) fn for_dimension(dimension: usize) -> Option<&'static Self> {
        let steps = dimension.checked_sub(17)?;
        if steps % 4 != 0 {
            return None;
        }
        Self::for_number(u8::try_from(steps / 4).ok()?)
    }

    /// The version of a symbol with these modules, going by their number alone.
    pub(crate) fn for_modules(modules: &BitMatrix) -> Option<&'static Self> {
        if modules.width() != modules.height() {
            return None;
        }
        Self::for_dimension(modules.width())
    }

    /// The version that the version information read from a symbol stands for. A symbol
    /// carries two copies; a copy that could not be read is `None`.
    ///
    /// The version whose information differs least from either copy wins, the lower version
    /// among equals, provided that no more than three bits differ.
    pub(crate) fn from_information(copies: [Option<u32>; 2]) -> Option<&'static Self> {
        let mut best: Option<(u32, u8)> = None;
        for (number, information) in (Self::FIRST_WITH_INFORMATION..).zip(VERSION_INFORMATION) {
            for copy in copies.into_iter().flatten() {
                let errors = (copy ^ information).count_ones();
                if best.is_none_or(|(fewest, _)| errors < fewest) {
                    best = Some((errors, number));
                }
            }
            if matches!(best, Some((0, _))) {
                break;
            }
        }
        let (errors, number) = best?;
        if errors > MAX_VERSION_INFORMATION_ERRORS {
            return None;
        }
        Self::for_number(number)
    }

    /// The number of modules along a side of a symbol of the version with this number.
    pub(crate) const fn dimension_of(number: u8) -> usize {
        // lossless: widening
        17 + 4 * number as usize
    }

    /// The version number, from 1 to 40.
    pub(crate) fn number(&self) -> u8 {
        self.number
    }

    /// The number of modules along a side of the symbol.
    pub(crate) fn dimension(&self) -> usize {
        Self::dimension_of(self.number)
    }

    /// The rows, and equally the columns, that alignment patterns are centred on. There is a
    /// pattern on every crossing, save the three that finder patterns occupy.
    pub(crate) fn alignment_centers(&self) -> &'static [u8] {
        self.alignment_centers
    }

    /// The error correction blocks of a symbol at this level.
    pub(crate) fn blocks(&self, level: ErrorCorrectionLevel) -> &EcBlocks {
        &self.blocks[level.index()]
    }

    /// The number of codewords in the symbol, data and error correction together.
    pub(crate) fn total_codewords(&self) -> usize {
        self.blocks[0].total_codewords()
    }

    /// The modules that do not carry codewords: finder, timing and alignment patterns, and
    /// format and version information.
    pub(crate) fn function_modules(&self) -> BitMatrix {
        let dimension = self.dimension();
        let mut modules = BitMatrix::new(dimension, dimension);

        // finder patterns with their separators and the format information around them
        modules.set_region(0, 0, 9, 9);
        modules.set_region(dimension - 8, 0, 8, 9);
        modules.set_region(0, dimension - 8, 9, 8);

        let centers = self.alignment_centers;
        let last = centers.len().saturating_sub(1);
        for (row, &y) in centers.iter().enumerate() {
            for (column, &x) in centers.iter().enumerate() {
                let on_finder_pattern = [(0, 0), (last, 0), (0, last)].contains(&(column, row));
                if !on_finder_pattern {
                    modules.set_region(usize::from(x) - 2, usize::from(y) - 2, 5, 5);
                }
            }
        }

        // timing patterns
        modules.set_region(6, 9, 1, dimension - 17);
        modules.set_region(9, 6, dimension - 17, 1);

        if self.number >= Self::FIRST_WITH_INFORMATION {
            modules.set_region(dimension - 11, 0, 3, 6);
            modules.set_region(0, dimension - 11, 6, 3);
        }

        modules
    }
}

#[cfg(test)]
mod tests {
    use super::{VERSION_INFORMATION, Version};
    use crate::qr::{ErrorCorrectionLevel, version_table::VERSIONS};

    const LEVELS: [ErrorCorrectionLevel; 4] = [
        ErrorCorrectionLevel::L,
        ErrorCorrectionLevel::M,
        ErrorCorrectionLevel::Q,
        ErrorCorrectionLevel::H,
    ];

    /// The number of codewords in each version, from ISO/IEC 18004:2006, table 1.
    const TOTAL_CODEWORDS: [usize; 40] = [
        26, 44, 70, 100, 134, 172, 196, 242, 292, 346, 404, 466, 532, 581, 655, 733, 815, 901, 991,
        1085, 1156, 1258, 1364, 1474, 1588, 1706, 1828, 1921, 2051, 2185, 2323, 2465, 2611, 2761,
        2876, 3034, 3196, 3362, 3532, 3706,
    ];

    #[test]
    fn versions_are_looked_up_by_number() {
        for number in 1..=40 {
            let version = Version::for_number(number).expect("a version");
            assert_eq!(version.number(), number);
            assert_eq!(version.dimension(), 17 + 4 * usize::from(number));
            assert_eq!(Version::dimension_of(number), version.dimension());
        }
        assert!(Version::for_number(0).is_none());
        assert!(Version::for_number(41).is_none());
        assert!(Version::for_number(u8::MAX).is_none());
    }

    #[test]
    fn versions_are_looked_up_by_dimension() {
        for dimension in 0..400 {
            let version = Version::for_dimension(dimension).map(Version::number);
            let expected = (21..=177)
                .contains(&dimension)
                .then(|| (dimension % 4 == 1).then(|| (dimension - 17) / 4))
                .flatten();
            assert_eq!(version.map(usize::from), expected, "dimension {dimension}");
        }
        assert!(Version::for_dimension(usize::MAX).is_none());
        assert!(Version::for_dimension(17 + 4 * 256).is_none());
    }

    #[test]
    fn version_of_modules_needs_a_square() {
        use crate::bits::BitMatrix;
        let number = |width, height| {
            Version::for_modules(&BitMatrix::new(width, height)).map(Version::number)
        };
        assert_eq!(number(21, 21), Some(1));
        assert_eq!(number(177, 177), Some(40));
        assert_eq!(number(21, 25), None);
        assert_eq!(number(22, 22), None);
        assert_eq!(number(0, 0), None);
    }

    #[test]
    fn codewords_fill_the_symbol_at_every_level() {
        for (version, expected) in VERSIONS.iter().zip(TOTAL_CODEWORDS) {
            assert_eq!(version.total_codewords(), expected, "version {version:?}");
            for level in LEVELS {
                let blocks = version.blocks(level);
                assert_eq!(blocks.total_codewords(), expected, "{version:?} {level}");
                assert!(blocks.count() >= 1 && blocks.short_count() >= 1);
                assert!(blocks.short_count() <= blocks.count());
                // a block must fit the code: 255 codewords at most
                let longest = blocks.short_data_codewords() + 1 + blocks.ec_codewords();
                assert!(longest <= 255, "{version:?} {level}");
            }
            // more protection leaves less room for data
            let data = LEVELS.map(|level| version.blocks(level).data_codewords());
            assert!(data.is_sorted_by(|a, b| a > b), "{version:?}");
        }
    }

    #[test]
    fn data_capacities_match_the_standard() {
        // ISO/IEC 18004:2006, table 7: data codewords at L, M, Q and H
        for (number, expected) in [
            (1, [19, 16, 13, 9]),
            (5, [108, 86, 62, 46]),
            (7, [156, 124, 88, 66]),
            (14, [461, 365, 261, 197]),
            (27, [1468, 1128, 808, 628]),
            (40, [2956, 2334, 1666, 1276]),
        ] {
            let version = Version::for_number(number).expect("a version");
            let data = LEVELS.map(|level| version.blocks(level).data_codewords());
            assert_eq!(data, expected, "version {number}");
        }
        // version 5 at Q: two blocks of 15 and two of 16 data codewords, 18 more each
        let blocks = Version::for_number(5)
            .expect("a version")
            .blocks(ErrorCorrectionLevel::Q);
        assert_eq!(
            (
                blocks.count(),
                blocks.short_count(),
                blocks.short_data_codewords(),
                blocks.ec_codewords()
            ),
            (4, 2, 15, 18)
        );
    }

    #[test]
    fn alignment_patterns_are_evenly_spread() {
        for version in &VERSIONS {
            let centers = version.alignment_centers();
            let number = usize::from(version.number());
            if number == 1 {
                assert!(centers.is_empty());
                continue;
            }
            assert_eq!(centers.len(), number / 7 + 2, "version {number}");
            assert_eq!(centers[0], 6);
            assert_eq!(
                usize::from(centers[centers.len() - 1]),
                version.dimension() - 7
            );
            assert!(centers.is_sorted_by(|a, b| a < b));
            // all gaps but the first are equal and even
            let gaps: Vec<u8> = centers.windows(2).map(|pair| pair[1] - pair[0]).collect();
            assert!(gaps[1..].windows(2).all(|pair| pair[0] == pair[1]));
            assert!(gaps[1..].iter().all(|gap| gap % 2 == 0));
        }
    }

    /// The version information for a version number: the number followed by the remainder
    /// of its division by the generator polynomial of the (18, 6) Golay code.
    fn version_information(number: u32) -> u32 {
        const GENERATOR: u32 = 0x1F25;
        let mut remainder = number << 12;
        for bit in (12..18).rev() {
            if remainder & (1 << bit) != 0 {
                remainder ^= GENERATOR << (bit - 12);
            }
        }
        (number << 12) | remainder
    }

    #[test]
    fn version_information_follows_from_the_generator_polynomial() {
        for (number, information) in (7..=40).zip(VERSION_INFORMATION) {
            assert_eq!(version_information(number), information, "version {number}");
        }
    }

    #[test]
    fn version_information_tolerates_three_bit_errors() {
        let decoded =
            |copies: [Option<u32>; 2]| Version::from_information(copies).map(Version::number);
        for (number, information) in (7..=40).zip(VERSION_INFORMATION) {
            assert_eq!(decoded([Some(information), None]), Some(number));
            assert_eq!(decoded([None, Some(information)]), Some(number));
            for first in 0..18 {
                for second in first..18 {
                    for third in second..18 {
                        // one to three distinct bits flipped
                        let damaged = information ^ (1 << first) ^ ((1 << second) ^ (1 << third));
                        let flipped = (damaged ^ information).count_ones();
                        if flipped == 0 {
                            continue;
                        }
                        assert_eq!(
                            decoded([Some(damaged), None]),
                            Some(number),
                            "version {number} with bits {first}, {second} and {third} flipped"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn version_information_with_four_bit_errors_is_rejected() {
        let decoded =
            |copies: [Option<u32>; 2]| Version::from_information(copies).map(Version::number);
        // the code has a minimum distance of eight: four errors are half way to another word
        let information = VERSION_INFORMATION[0];
        let damaged = information ^ 0b1111;
        assert_eq!(decoded([Some(damaged), None]), None);
        assert_eq!(decoded([Some(damaged), Some(damaged)]), None);
        assert_eq!(decoded([None, None]), None);
        assert_eq!(decoded([Some(0), Some(0x3FFFF)]), None);

        // the better copy decides
        assert_eq!(decoded([Some(damaged), Some(information)]), Some(7));
        assert_eq!(decoded([Some(information ^ 0b111), Some(damaged)]), Some(7));
        // and two copies of different versions go to the one with fewer errors
        let (seven, forty) = (VERSION_INFORMATION[0], VERSION_INFORMATION[33]);
        assert_eq!(decoded([Some(seven ^ 0b11), Some(forty ^ 0b1)]), Some(40));
        assert_eq!(decoded([Some(seven ^ 0b1), Some(forty ^ 0b11)]), Some(7));
        // or, with as many errors each, to the lower version
        assert_eq!(decoded([Some(forty ^ 0b1), Some(seven ^ 0b1)]), Some(7));
    }

    #[test]
    fn function_modules_leave_room_for_exactly_the_codewords() {
        for version in &VERSIONS {
            let modules = version.function_modules();
            let dimension = version.dimension();
            assert_eq!((modules.width(), modules.height()), (dimension, dimension));
            let free = (0..dimension)
                .flat_map(|y| modules.row(y).collect::<Vec<_>>())
                .filter(|&function| !function)
                .count();
            // up to seven remainder bits are left over
            assert_eq!(free / 8, version.total_codewords(), "{version:?}");
            assert!(free % 8 < 8);
            let remainder = match version.number() {
                2..=6 => 7,
                14..=20 | 28..=34 => 3,
                21..=27 => 4,
                _ => 0,
            };
            assert_eq!(free % 8, remainder, "version {}", version.number());
        }
    }

    #[test]
    fn function_modules_cover_the_fixed_patterns() {
        let version = Version::for_number(7).expect("a version");
        let modules = version.function_modules();
        for (x, y, function) in [
            // finder patterns, separators and format information
            (0, 0, true),
            (8, 8, true),
            (9, 9, false),
            (44, 8, true),
            (37, 8, true),
            (36, 7, false),
            (8, 44, true),
            (8, 37, true),
            (9, 37, false),
            // timing patterns
            (6, 20, true),
            (20, 6, true),
            (7, 14, false),
            // alignment patterns at 6, 22 and 38, but not on the finder patterns
            (22, 22, true),
            (24, 24, true),
            (25, 25, false),
            (38, 38, true),
            (22, 4, true),
            (4, 22, true),
            (40, 4, true),
            // version information
            (34, 0, true),
            (36, 5, true),
            (33, 5, false),
            (0, 34, true),
            (5, 36, true),
            (5, 33, false),
            // data
            (44, 44, false),
            (20, 30, false),
        ] {
            assert_eq!(modules.get(x, y), function, "module ({x}, {y})");
        }
        // version 6 has no version information
        let modules = Version::for_number(6)
            .expect("a version")
            .function_modules();
        assert!(!modules.get(30, 0) && !modules.get(0, 30));
    }
}
