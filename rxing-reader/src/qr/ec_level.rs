//! Error correction levels.

use std::fmt;

/// How much of a symbol may be damaged and still be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCorrectionLevel {
    /// About 7% of the codewords can be restored.
    L,
    /// About 15% of the codewords can be restored.
    M,
    /// About 25% of the codewords can be restored.
    Q,
    /// About 30% of the codewords can be restored.
    H,
}

impl ErrorCorrectionLevel {
    /// The level that the two-bit field of the format information stands for; higher bits
    /// are ignored.
    pub(crate) const fn from_format_bits(bits: u8) -> Self {
        match bits & 0b11 {
            0b00 => Self::M,
            0b01 => Self::L,
            0b10 => Self::H,
            _ => Self::Q,
        }
    }

    /// The position of the level in order of increasing protection.
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::L => 0,
            Self::M => 1,
            Self::Q => 2,
            Self::H => 3,
        }
    }
}

impl fmt::Display for ErrorCorrectionLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::L => "L",
            Self::M => "M",
            Self::Q => "Q",
            Self::H => "H",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ErrorCorrectionLevel::{self, H, L, M, Q};

    #[test]
    fn format_bits_are_not_in_order_of_protection() {
        let levels = [0, 1, 2, 3].map(ErrorCorrectionLevel::from_format_bits);
        assert_eq!(levels, [M, L, H, Q]);
        // only the low two bits count
        assert_eq!(ErrorCorrectionLevel::from_format_bits(0b1111_1110), H);
    }

    #[test]
    fn levels_are_indexed_by_increasing_protection() {
        assert_eq!([L, M, Q, H].map(ErrorCorrectionLevel::index), [0, 1, 2, 3]);
    }

    #[test]
    fn levels_print_as_their_letter() {
        assert_eq!(
            [L, M, Q, H].map(|level| level.to_string()),
            ["L", "M", "Q", "H"]
        );
    }
}
