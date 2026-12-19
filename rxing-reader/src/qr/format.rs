//! Format information: the error correction level and data mask of a symbol.

use super::ErrorCorrectionLevel;

/// The pattern that format information is XORed with before it is placed in a symbol.
const MASK: u16 = 0x5412;

/// The most bit errors a copy of the format information may have and still be trusted.
const MAX_ERRORS: u32 = 3;

/// The 32 format information words as they appear in a symbol: five data bits, ten bits of
/// error correction, masked. The index is the value of the data bits.
const MASKED_WORDS: [u16; 32] = [
    0x5412, 0x5125, 0x5E7C, 0x5B4B, 0x45F9, 0x40CE, 0x4F97, 0x4AA0, 0x77C4, 0x72F3, 0x7DAA, 0x789D,
    0x662F, 0x6318, 0x6C41, 0x6976, 0x1689, 0x13BE, 0x1CE7, 0x19D0, 0x0762, 0x0255, 0x0D0C, 0x083B,
    0x355F, 0x3068, 0x3F31, 0x3A06, 0x24B4, 0x2183, 0x2EDA, 0x2BED,
];

/// One of the eight patterns that the data modules of a symbol are XORed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataMask {
    Pattern000,
    Pattern001,
    Pattern010,
    Pattern011,
    Pattern100,
    Pattern101,
    Pattern110,
    Pattern111,
}

impl DataMask {
    const ALL: [Self; 8] = [
        Self::Pattern000,
        Self::Pattern001,
        Self::Pattern010,
        Self::Pattern011,
        Self::Pattern100,
        Self::Pattern101,
        Self::Pattern110,
        Self::Pattern111,
    ];

    /// The mask that the three-bit field of the format information stands for; higher bits
    /// are ignored.
    const fn from_format_bits(bits: u8) -> Self {
        // lossless: the index is below eight
        Self::ALL[(bits & 0b111) as usize]
    }

    /// The reference number of the mask, from 0 to 7.
    pub(crate) const fn reference(self) -> u8 {
        // lossless: the enum has eight variants
        self as u8
    }

    /// Whether the mask inverts the module in column `x` of row `y`.
    pub(crate) const fn is_masked(self, x: usize, y: usize) -> bool {
        match self {
            Self::Pattern000 => (y + x).is_multiple_of(2),
            Self::Pattern001 => y.is_multiple_of(2),
            Self::Pattern010 => x.is_multiple_of(3),
            Self::Pattern011 => (y + x).is_multiple_of(3),
            Self::Pattern100 => (y / 2 + x / 3).is_multiple_of(2),
            Self::Pattern101 => (y * x).is_multiple_of(6),
            Self::Pattern110 => (y * x) % 6 < 3,
            Self::Pattern111 => (y + x + (y * x) % 3).is_multiple_of(2),
        }
    }
}

/// What the format information of a symbol says, and what reading it gave away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FormatInformation {
    pub(crate) error_correction_level: ErrorCorrectionLevel,
    pub(crate) data_mask: DataMask,
    /// The symbol is mirrored along its diagonal: rows and columns are swapped.
    pub(crate) mirrored: bool,
}

impl FormatInformation {
    /// Decodes the two copies of the format information of a symbol.
    ///
    /// `primary` holds the fifteen bits around the top-left finder pattern. `secondary`
    /// holds sixteen bits: the eight modules of column 8 from the bottom up, then the last
    /// eight modules of row 8. One of them is the module that is always dark; which one
    /// depends on whether the symbol is mirrored, so both readings are tried.
    ///
    /// Among all readings the format word with the fewest bit errors wins, provided that no
    /// more than three bits differ. Format information that was never masked is accepted
    /// as well.
    pub(crate) fn decode(primary: u16, secondary: u16) -> Option<Self> {
        let readings = [
            (primary, false),
            (((secondary >> 1) & 0x7F00) | (secondary & 0x00FF), false),
            (mirror(primary), true),
            (
                mirror(((secondary >> 1) & 0x7F80) | (secondary & 0x007F)),
                true,
            ),
        ];

        let mut best: Option<(u32, u8, bool)> = None;
        for mask in [MASK, 0] {
            for (bits, mirrored) in readings {
                for (data, word) in (0_u8..).zip(MASKED_WORDS) {
                    let errors = (bits ^ mask ^ word ^ MASK).count_ones();
                    if best.is_none_or(|(fewest, ..)| errors < fewest) {
                        best = Some((errors, data, mirrored));
                    }
                }
            }
        }

        let (errors, data, mirrored) = best?;
        if errors > MAX_ERRORS {
            return None;
        }
        Some(Self {
            error_correction_level: ErrorCorrectionLevel::from_format_bits(data >> 3),
            data_mask: DataMask::from_format_bits(data),
            mirrored,
        })
    }
}

/// Reverses the order of fifteen bits.
const fn mirror(bits: u16) -> u16 {
    bits.reverse_bits() >> 1
}

#[cfg(test)]
mod tests {
    use super::{DataMask, FormatInformation, MASK, MASKED_WORDS, mirror};
    use crate::{bits::BitMatrix, qr::ErrorCorrectionLevel};

    /// The sixteen bits read from the second copy of an upright symbol: the word with the
    /// dark module after its first seven bits.
    fn secondary_of(word: u16) -> u16 {
        ((word & 0x7F00) << 1) | 0x0100 | (word & 0x00FF)
    }

    /// The same for a symbol that is mirrored: the bits come in reverse order, and the dark
    /// module after the first eight.
    fn mirrored_secondary_of(word: u16) -> u16 {
        let reversed = mirror(word);
        ((reversed & 0x7F80) << 1) | 0x0080 | (reversed & 0x007F)
    }

    fn expected(data: u8, mirrored: bool) -> FormatInformation {
        FormatInformation {
            error_correction_level: ErrorCorrectionLevel::from_format_bits(data >> 3),
            data_mask: DataMask::ALL[usize::from(data & 0b111)],
            mirrored,
        }
    }

    /// The fewest bit errors between fifteen bits and any format word, masked or not.
    fn distance_to_nearest_word(bits: u16) -> u32 {
        MASKED_WORDS
            .iter()
            .flat_map(|word| [bits ^ word, bits ^ word ^ MASK])
            .map(u16::count_ones)
            .min()
            .expect("words")
    }

    #[test]
    fn words_hold_their_index_and_a_bch_remainder() {
        const GENERATOR: u16 = 0x537;
        for (data, masked) in (0_u16..).zip(MASKED_WORDS) {
            let mut remainder = data << 10;
            for bit in (10..15).rev() {
                if remainder & (1 << bit) != 0 {
                    remainder ^= GENERATOR << (bit - 10);
                }
            }
            assert_eq!(masked ^ MASK, (data << 10) | remainder, "data {data}");
        }
    }

    #[test]
    fn every_word_decodes_to_its_level_and_mask() {
        for (data, word) in (0_u8..).zip(MASKED_WORDS) {
            let decoded = FormatInformation::decode(word, secondary_of(word));
            assert_eq!(decoded, Some(expected(data, false)), "data {data}");
        }
        // the level is in the upper two bits, the mask in the lower three
        let decoded = FormatInformation::decode(MASKED_WORDS[0b01_101], 0).expect("a word");
        assert_eq!(decoded.error_correction_level, ErrorCorrectionLevel::L);
        assert_eq!(decoded.data_mask, DataMask::Pattern101);
        assert_eq!(decoded.data_mask.reference(), 5);
    }

    #[test]
    fn unmasked_words_decode_as_well() {
        for (data, word) in (0_u8..).zip(MASKED_WORDS) {
            let unmasked = word ^ MASK;
            let decoded = FormatInformation::decode(unmasked, secondary_of(unmasked));
            assert_eq!(decoded, Some(expected(data, false)), "data {data}");
        }
    }

    #[test]
    fn up_to_three_bit_errors_are_corrected() {
        let (mut cases, mut corrected) = (0, 0);
        for (data, word) in (0_u8..).zip(MASKED_WORDS) {
            for first in 0..15 {
                for second in first..15 {
                    for third in second..15 {
                        // one to three distinct bits flipped, in both copies
                        let damaged = word ^ (1 << first) ^ (1 << second) ^ (1 << third);
                        let errors = (damaged ^ word).count_ones();
                        let secondary = secondary_of(damaged);
                        let decoded = FormatInformation::decode(damaged, secondary);

                        // the damage may make another reading look better: the bits read
                        // as never masked, or the symbol read as mirrored
                        let never_masked = MASKED_WORDS
                            .iter()
                            .map(|other| (damaged ^ other ^ MASK).count_ones())
                            .min()
                            .expect("words");
                        let as_mirrored = [
                            mirror(damaged),
                            mirror(((secondary >> 1) & 0x7F80) | (secondary & 0x007F)),
                        ]
                        .map(distance_to_nearest_word);
                        let ambiguous =
                            never_masked.min(as_mirrored[0]).min(as_mirrored[1]) < errors;

                        cases += 1;
                        if decoded == Some(expected(data, false)) {
                            corrected += 1;
                        } else {
                            assert!(
                                ambiguous,
                                "data {data} with bits {first}, {second} and {third} flipped"
                            );
                        }
                    }
                }
            }
        }
        // with the same damage to both copies, a quarter of the cases are ambiguous
        assert!(corrected * 2 > cases, "{corrected} of {cases} corrected");
    }

    #[test]
    fn one_good_copy_is_enough() {
        for (data, word) in (0_u8..).zip(MASKED_WORDS) {
            for (primary, secondary) in
                [(word, 0x0000), (word, 0xFFFF), (0x0000, secondary_of(word))]
            {
                let decoded = FormatInformation::decode(primary, secondary);
                assert_eq!(decoded, Some(expected(data, false)), "data {data}");
            }
        }
    }

    #[test]
    fn readings_are_accepted_within_three_bit_errors_only() {
        let mut rejected = 0;
        for bits in 0..=0x7FFF_u16 {
            // both copies say the same; read as mirrored, the second copy says something else
            let secondary = secondary_of(bits);
            let readings = [
                bits,
                mirror(bits),
                mirror(((secondary >> 1) & 0x7F80) | (secondary & 0x007F)),
            ];
            let nearest = readings
                .map(distance_to_nearest_word)
                .into_iter()
                .min()
                .expect("three readings");
            let decoded = FormatInformation::decode(bits, secondary);
            assert_eq!(decoded.is_some(), nearest <= 3, "{bits:#06x}");
            rejected += u32::from(decoded.is_none());
        }
        assert!(rejected > 0);
    }

    #[test]
    fn four_bit_errors_are_not_corrected() {
        // the words are at least seven bits apart, so four errors never lead back
        for (data, word) in (0_u8..).zip(MASKED_WORDS) {
            let damaged = word ^ 0b1111;
            let decoded = FormatInformation::decode(damaged, secondary_of(damaged));
            assert_ne!(decoded, Some(expected(data, false)), "data {data}");
        }
    }

    #[test]
    fn mirrored_symbols_are_recognized() {
        let mut checked = 0;
        for (data, word) in (0_u8..).zip(MASKED_WORDS) {
            let primary = mirror(word);
            let secondary = mirrored_secondary_of(word);
            // some words read backwards are words as well; those are taken as upright
            let upright_secondary = ((secondary >> 1) & 0x7F00) | (secondary & 0x00FF);
            if distance_to_nearest_word(primary) == 0
                || distance_to_nearest_word(upright_secondary) == 0
            {
                continue;
            }
            let decoded = FormatInformation::decode(primary, secondary);
            assert_eq!(decoded, Some(expected(data, true)), "data {data}");
            checked += 1;
        }
        assert!(checked >= 24, "only {checked} words checked");
    }

    #[test]
    fn mirroring_reverses_fifteen_bits() {
        assert_eq!(mirror(0b000_0000_0000_0001), 0b100_0000_0000_0000);
        assert_eq!(mirror(0b101_0000_0000_0011), 0b110_0000_0000_0101);
        for bits in [0, 0x7FFF, 0x1234, 0x5412] {
            assert_eq!(mirror(mirror(bits)), bits);
        }
    }

    #[test]
    fn masks_follow_the_patterns_of_the_standard() {
        // ISO/IEC 18004:2006, figure 21: the top-left 6 by 6 modules of each pattern
        let patterns: [[&str; 6]; 8] = [
            ["#.#.#.", ".#.#.#", "#.#.#.", ".#.#.#", "#.#.#.", ".#.#.#"],
            ["######", "......", "######", "......", "######", "......"],
            ["#..#..", "#..#..", "#..#..", "#..#..", "#..#..", "#..#.."],
            ["#..#..", "..#..#", ".#..#.", "#..#..", "..#..#", ".#..#."],
            ["###...", "###...", "...###", "...###", "###...", "###..."],
            ["######", "#.....", "#..#..", "#.#.#.", "#..#..", "#....."],
            ["######", "###...", "##.##.", "#.#.#.", "#.##.#", "#...##"],
            ["#.#.#.", "...###", "#...##", ".#.#.#", "###...", ".###.."],
        ];
        for (mask, rows) in DataMask::ALL.into_iter().zip(patterns) {
            let expected = BitMatrix::parse(&rows);
            for y in 0..6 {
                for x in 0..6 {
                    assert_eq!(
                        mask.is_masked(x, y),
                        expected.get(x, y),
                        "{mask:?} ({x}, {y})"
                    );
                }
            }
            // every pattern repeats after six, or twelve, modules in both directions
            for (x, y) in [(0, 0), (5, 3), (2, 11), (7, 4)] {
                assert_eq!(mask.is_masked(x, y), mask.is_masked(x + 12, y), "{mask:?}");
                assert_eq!(mask.is_masked(x, y), mask.is_masked(x, y + 12), "{mask:?}");
            }
        }
    }

    #[test]
    fn masks_are_numbered_in_order() {
        for (reference, mask) in (0_u8..).zip(DataMask::ALL) {
            assert_eq!(mask.reference(), reference);
            assert_eq!(DataMask::from_format_bits(reference), mask);
            assert_eq!(DataMask::from_format_bits(reference | 0b1111_1000), mask);
        }
    }
}
