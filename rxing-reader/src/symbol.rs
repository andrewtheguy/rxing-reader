//! What decoding a symbol yields.

use std::fmt;

use crate::qr::{Eci, ErrorCorrectionLevel, Mode};

/// A decoded QR symbol: its content and how it was encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrSymbol {
    /// The content, byte for byte as encoded. Text is not converted from the character set
    /// it is in; [`ecis`](Self::ecis) names the character sets.
    pub bytes: Vec<u8>,
    /// The version of the symbol, from 1 to 40. A symbol of version `n` is `17 + 4 * n`
    /// modules wide and high.
    pub version: u8,
    /// The error correction level.
    pub error_correction_level: ErrorCorrectionLevel,
    /// The reference number of the data mask pattern, from 0 to 7.
    pub mask: u8,
    /// The modes of the segments of the symbol, each once, in order of first appearance.
    pub modes: Vec<Mode>,
    /// The header of a symbol that is part of a structured append sequence.
    pub structured_append: Option<StructuredAppend>,
    /// The character sets of the content, in order.
    ///
    /// If the symbol designates character sets (it has segments of [`Mode::Eci`]), these are
    /// the designated ones. Otherwise there is one entry for every data segment, with the
    /// character set that its mode implies; [`Eci::Unknown`] for bytes.
    pub ecis: Vec<Eci>,
    /// The symbology identifier a reader would transmit ahead of the content.
    pub symbology: SymbologyIdentifier,
}

/// The header of a symbol that is one of up to sixteen that together hold one message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructuredAppend {
    /// The position of the symbol in the sequence, from 0.
    pub index: u8,
    /// The number of symbols in the sequence, less one.
    pub count: u8,
    /// The XOR of all bytes of the whole message; the same in every symbol of a sequence.
    pub parity: u8,
}

/// Identifies the symbology of a symbol and how its content is to be interpreted, as
/// specified in ISO/IEC 15424.
///
/// Displays as the identifier itself, such as `]Q1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SymbologyIdentifier {
    /// The code character of the symbology: always `Q`.
    pub code: char,
    /// The modifier: `1` for plain data, `3` for data in GS1 format, and `5` for data in the
    /// format of an AIM application indicator. A symbol that designates character sets, one
    /// whose [`QrSymbol::modes`] hold [`Mode::Eci`], has the next even modifier instead: `2`,
    /// `4` or `6`.
    ///
    /// In transmitted data the even modifiers announce the ECI protocol, with the character
    /// sets as escape sequences among the data and backslashes doubled. Here they only say
    /// that character sets are designated, as in ZXing: the content is the bytes as encoded
    /// whatever the modifier, and the character sets are apart in [`QrSymbol::ecis`].
    pub modifier: char,
    /// Which application identifier scheme the content follows.
    pub ai_flag: AiFlag,
}

impl fmt::Display for SymbologyIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "]{}{}", self.code, self.modifier)
    }
}

/// Whether the content of a symbol is a sequence of application identifiers and their data,
/// and by whose rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiFlag {
    /// The content is plain data.
    None,
    /// The content follows the GS1 General Specifications (FNC1 in first position).
    Gs1,
    /// The content follows the specification named by the application indicator that the
    /// content starts with (FNC1 in second position).
    Aim,
}

/// Prints `None`, `GS1` or `Aim`.
impl fmt::Display for AiFlag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "None",
            Self::Gs1 => "GS1",
            Self::Aim => "Aim",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{AiFlag, SymbologyIdentifier};

    #[test]
    fn symbology_identifier_prints_as_transmitted() {
        let identifier = SymbologyIdentifier {
            code: 'Q',
            modifier: '3',
            ai_flag: AiFlag::Gs1,
        };
        assert_eq!(identifier.to_string(), "]Q3");
    }

    #[test]
    fn ai_flags_print_as_their_name() {
        let names = [AiFlag::None, AiFlag::Gs1, AiFlag::Aim].map(|flag| flag.to_string());
        assert_eq!(names, ["None", "GS1", "Aim"]);
    }
}
