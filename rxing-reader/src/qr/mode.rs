//! The modes a symbol's data is encoded in.

use std::fmt;

/// What a segment of a symbol's bit stream holds. Every segment starts with a four-bit
/// indicator of its mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Decimal digits, three to ten bits.
    Numeric,
    /// Digits, upper case letters and nine symbols, two to eleven bits.
    Alphanumeric,
    /// The header of a symbol that is one of a sequence.
    StructuredAppend,
    /// Bytes.
    Byte,
    /// A marker that the data is formatted to the GS1 specification.
    Fnc1FirstPosition,
    /// A change of the character set the bytes that follow are in.
    Eci,
    /// Double-byte Shift JIS characters, thirteen bits each.
    Kanji,
    /// A marker that the data is formatted to an industry specification named by an
    /// application indicator.
    Fnc1SecondPosition,
    /// Double-byte GB 2312 characters, thirteen bits each.
    Hanzi,
}

impl Mode {
    /// The width of a mode indicator.
    pub(crate) const INDICATOR_BITS: u32 = 4;

    /// The mode a mode indicator stands for. The terminator, `0`, is no mode.
    pub(crate) const fn from_indicator(indicator: u32) -> Option<Self> {
        Some(match indicator {
            0x1 => Self::Numeric,
            0x2 => Self::Alphanumeric,
            0x3 => Self::StructuredAppend,
            0x4 => Self::Byte,
            0x5 => Self::Fnc1FirstPosition,
            0x7 => Self::Eci,
            0x8 => Self::Kanji,
            0x9 => Self::Fnc1SecondPosition,
            0xD => Self::Hanzi,
            _ => return None,
        })
    }

    /// The width of the character count that follows the indicator of this mode in a symbol
    /// of the version with this number, or `None` for a mode that has no character count.
    pub(crate) const fn character_count_bits(self, version_number: u8) -> Option<u32> {
        let widths = match self {
            Self::Numeric => [10, 12, 14],
            Self::Alphanumeric => [9, 11, 13],
            Self::Byte => [8, 16, 16],
            Self::Kanji | Self::Hanzi => [8, 10, 12],
            Self::StructuredAppend
            | Self::Fnc1FirstPosition
            | Self::Eci
            | Self::Fnc1SecondPosition => return None,
        };
        Some(match version_number {
            ..=9 => widths[0],
            10..=26 => widths[1],
            _ => widths[2],
        })
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Numeric => "Numeric",
            Self::Alphanumeric => "Alphanumeric",
            Self::StructuredAppend => "StructuredAppend",
            Self::Byte => "Byte",
            Self::Fnc1FirstPosition => "Fnc1FirstPosition",
            Self::Eci => "Eci",
            Self::Kanji => "Kanji",
            Self::Fnc1SecondPosition => "Fnc1SecondPosition",
            Self::Hanzi => "Hanzi",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Mode;

    const ALL: [(u32, Mode); 9] = [
        (0x1, Mode::Numeric),
        (0x2, Mode::Alphanumeric),
        (0x3, Mode::StructuredAppend),
        (0x4, Mode::Byte),
        (0x5, Mode::Fnc1FirstPosition),
        (0x7, Mode::Eci),
        (0x8, Mode::Kanji),
        (0x9, Mode::Fnc1SecondPosition),
        (0xD, Mode::Hanzi),
    ];

    #[test]
    fn every_indicator_is_a_mode_or_none() {
        for indicator in 0..=0xF {
            let expected = ALL
                .iter()
                .find(|&&(known, _)| known == indicator)
                .map(|&(_, mode)| mode);
            assert_eq!(Mode::from_indicator(indicator), expected, "{indicator:#x}");
        }
        // the terminator and values wider than an indicator
        assert_eq!(Mode::from_indicator(0), None);
        assert_eq!(Mode::from_indicator(0x11), None);
        assert_eq!(Mode::from_indicator(u32::MAX), None);
    }

    #[test]
    fn character_counts_widen_with_the_version() {
        let widths = |mode: Mode| [1, 9, 10, 26, 27, 40].map(|v| mode.character_count_bits(v));
        let some = |widths: [u32; 6]| widths.map(Some);
        assert_eq!(widths(Mode::Numeric), some([10, 10, 12, 12, 14, 14]));
        assert_eq!(widths(Mode::Alphanumeric), some([9, 9, 11, 11, 13, 13]));
        assert_eq!(widths(Mode::Byte), some([8, 8, 16, 16, 16, 16]));
        assert_eq!(widths(Mode::Kanji), some([8, 8, 10, 10, 12, 12]));
        assert_eq!(widths(Mode::Hanzi), some([8, 8, 10, 10, 12, 12]));
    }

    #[test]
    fn modes_without_characters_have_no_count() {
        for mode in [
            Mode::StructuredAppend,
            Mode::Fnc1FirstPosition,
            Mode::Eci,
            Mode::Fnc1SecondPosition,
        ] {
            for version in [1, 10, 27] {
                assert_eq!(mode.character_count_bits(version), None, "{mode}");
            }
        }
    }

    #[test]
    fn modes_print_as_their_name() {
        let names: Vec<String> = ALL.iter().map(|(_, mode)| mode.to_string()).collect();
        assert_eq!(
            names,
            [
                "Numeric",
                "Alphanumeric",
                "StructuredAppend",
                "Byte",
                "Fnc1FirstPosition",
                "Eci",
                "Kanji",
                "Fnc1SecondPosition",
                "Hanzi"
            ]
        );
    }
}
