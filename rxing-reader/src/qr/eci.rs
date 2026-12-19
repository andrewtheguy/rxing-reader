//! Extended channel interpretations: the character sets a symbol's bytes may be declared in.

use std::fmt;

/// The largest assignment number an ECI designator can carry.
const MAX_ASSIGNMENT_NUMBER: u32 = 999_999;

/// A character set, as named by an extended channel interpretation (ECI) designator or
/// implied by the mode of a segment.
///
/// The decoder does not convert text; it reports which character sets the bytes of a symbol
/// are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Eci {
    /// A character set this crate has no name for, or none at all: the bytes of a byte
    /// segment that no designator precedes.
    Unknown,
    /// Code page 437, the character set of the IBM PC.
    Cp437,
    /// ISO 8859-1, Latin-1: Western European.
    Iso8859_1,
    /// ISO 8859-2, Latin-2: Central European.
    Iso8859_2,
    /// ISO 8859-3, Latin-3: South European.
    Iso8859_3,
    /// ISO 8859-4, Latin-4: North European.
    Iso8859_4,
    /// ISO 8859-5: Cyrillic.
    Iso8859_5,
    /// ISO 8859-6: Arabic.
    Iso8859_6,
    /// ISO 8859-7: Greek.
    Iso8859_7,
    /// ISO 8859-8: Hebrew.
    Iso8859_8,
    /// ISO 8859-9, Latin-5: Turkish.
    Iso8859_9,
    /// ISO 8859-10, Latin-6: Nordic.
    Iso8859_10,
    /// ISO 8859-11: Thai.
    Iso8859_11,
    /// ISO 8859-13, Latin-7: Baltic.
    Iso8859_13,
    /// ISO 8859-14, Latin-8: Celtic.
    Iso8859_14,
    /// ISO 8859-15, Latin-9: Western European with the euro sign.
    Iso8859_15,
    /// ISO 8859-16, Latin-10: South-Eastern European.
    Iso8859_16,
    /// Shift JIS: Japanese.
    ShiftJis,
    /// Windows-1250: Central European.
    Cp1250,
    /// Windows-1251: Cyrillic.
    Cp1251,
    /// Windows-1252: Western European.
    Cp1252,
    /// Windows-1256: Arabic.
    Cp1256,
    /// UTF-16, big-endian.
    Utf16Be,
    /// UTF-8.
    Utf8,
    /// ASCII, the international reference version of ISO 646.
    Ascii,
    /// Big5: traditional Chinese.
    Big5,
    /// GB 2312: simplified Chinese.
    Gb2312,
    /// EUC-KR: Korean.
    EucKr,
    /// GB 18030: Chinese.
    Gb18030,
    /// UTF-16, little-endian.
    Utf16Le,
    /// UTF-32, big-endian.
    Utf32Be,
    /// UTF-32, little-endian.
    Utf32Le,
    /// The invariant subset of ISO 646.
    Iso646Inv,
    /// Eight-bit binary data.
    Binary,
}

impl Eci {
    /// The number the character set is assigned in the ECI specification.
    #[must_use]
    pub const fn assignment_number(self) -> Option<u32> {
        Some(match self {
            Self::Unknown => return None,
            Self::Cp437 => 2,
            Self::Iso8859_1 => 3,
            Self::Iso8859_2 => 4,
            Self::Iso8859_3 => 5,
            Self::Iso8859_4 => 6,
            Self::Iso8859_5 => 7,
            Self::Iso8859_6 => 8,
            Self::Iso8859_7 => 9,
            Self::Iso8859_8 => 10,
            Self::Iso8859_9 => 11,
            Self::Iso8859_10 => 12,
            Self::Iso8859_11 => 13,
            Self::Iso8859_13 => 15,
            Self::Iso8859_14 => 16,
            Self::Iso8859_15 => 17,
            Self::Iso8859_16 => 18,
            Self::ShiftJis => 20,
            Self::Cp1250 => 21,
            Self::Cp1251 => 22,
            Self::Cp1252 => 23,
            Self::Cp1256 => 24,
            Self::Utf16Be => 25,
            Self::Utf8 => 26,
            Self::Ascii => 27,
            Self::Big5 => 28,
            Self::Gb2312 => 29,
            Self::EucKr => 30,
            Self::Gb18030 => 32,
            Self::Utf16Le => 33,
            Self::Utf32Be => 34,
            Self::Utf32Le => 35,
            Self::Iso646Inv => 170,
            Self::Binary => 899,
        })
    }

    /// The character set with this assignment number. Numbers above 999 999 cannot be
    /// encoded and give `None`; numbers that are merely not known give [`Eci::Unknown`].
    pub(crate) const fn from_assignment_number(number: u32) -> Option<Self> {
        if number > MAX_ASSIGNMENT_NUMBER {
            return None;
        }
        Some(match number {
            // 0 and 1 are the older numbers of the two default character sets
            0 | 2 => Self::Cp437,
            1 | 3 => Self::Iso8859_1,
            4 => Self::Iso8859_2,
            5 => Self::Iso8859_3,
            6 => Self::Iso8859_4,
            7 => Self::Iso8859_5,
            8 => Self::Iso8859_6,
            9 => Self::Iso8859_7,
            10 => Self::Iso8859_8,
            11 => Self::Iso8859_9,
            12 => Self::Iso8859_10,
            13 => Self::Iso8859_11,
            15 => Self::Iso8859_13,
            16 => Self::Iso8859_14,
            17 => Self::Iso8859_15,
            18 => Self::Iso8859_16,
            20 => Self::ShiftJis,
            21 => Self::Cp1250,
            22 => Self::Cp1251,
            23 => Self::Cp1252,
            24 => Self::Cp1256,
            25 => Self::Utf16Be,
            26 => Self::Utf8,
            27 => Self::Ascii,
            28 => Self::Big5,
            29 => Self::Gb2312,
            30 => Self::EucKr,
            32 => Self::Gb18030,
            33 => Self::Utf16Le,
            34 => Self::Utf32Be,
            35 => Self::Utf32Le,
            170 => Self::Iso646Inv,
            899 => Self::Binary,
            _ => Self::Unknown,
        })
    }
}

/// Prints the assignment number, or `unknown`.
impl fmt::Display for Eci {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.assignment_number() {
            Some(number) => write!(f, "{number}"),
            None => f.write_str("unknown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Eci;

    #[test]
    fn assignment_numbers_round_trip() {
        let mut known = 0;
        for number in 0..=1000 {
            let eci = Eci::from_assignment_number(number).expect("a number in range");
            match eci.assignment_number() {
                // the two default character sets have an older number as well
                Some(assigned) if number < 2 => assert_eq!(assigned, number + 2),
                Some(assigned) => {
                    assert_eq!(assigned, number);
                    known += 1;
                }
                None => assert_eq!(eci, Eci::Unknown),
            }
        }
        assert_eq!(known, 33);
    }

    #[test]
    fn numbers_without_a_name_are_unknown() {
        for number in [14, 19, 31, 36, 169, 171, 898, 900, 999_999] {
            assert_eq!(Eci::from_assignment_number(number), Some(Eci::Unknown));
        }
    }

    #[test]
    fn numbers_that_cannot_be_encoded_are_rejected() {
        assert_eq!(Eci::from_assignment_number(1_000_000), None);
        assert_eq!(Eci::from_assignment_number(u32::MAX), None);
    }

    #[test]
    fn prints_the_assignment_number() {
        assert_eq!(Eci::Utf8.to_string(), "26");
        assert_eq!(Eci::Iso8859_1.to_string(), "3");
        assert_eq!(Eci::Iso646Inv.to_string(), "170");
        assert_eq!(Eci::Binary.to_string(), "899");
        assert_eq!(Eci::Unknown.to_string(), "unknown");
    }
}
