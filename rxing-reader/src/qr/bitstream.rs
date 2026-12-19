//! Decoding the bit stream of a symbol: a sequence of segments, each a mode indicator
//! followed by what the mode calls for.

use crate::{
    bits::BitSource,
    symbol::{AiFlag, StructuredAppend, SymbologyIdentifier},
};

use super::{DecodeError, Eci, Mode};

/// The characters of alphanumeric mode, in the order of their values.
const ALPHANUMERIC: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// The character that separates the fields of data in GS1 format; encoded as `%` in
/// alphanumeric mode.
const GROUP_SEPARATOR: u8 = 0x1D;

/// What the bit stream of a symbol holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Content {
    pub(super) bytes: Vec<u8>,
    pub(super) ecis: Vec<Eci>,
    pub(super) modes: Vec<Mode>,
    pub(super) structured_append: Option<StructuredAppend>,
    pub(super) symbology: SymbologyIdentifier,
}

/// The bytes decoded so far and the character sets they are in.
#[derive(Debug, Default)]
struct Output {
    bytes: Vec<u8>,
    ecis: Vec<Eci>,
    /// An ECI segment has designated a character set.
    designated: bool,
    /// A segment of data has begun, be it one of no characters.
    has_data: bool,
}

impl Output {
    /// Notes a segment of data in a mode that implies this character set. Once the symbol
    /// has designated a character set, modes imply nothing.
    fn begin_segment(&mut self, implied: Eci) {
        self.has_data = true;
        if !self.designated {
            self.ecis.push(implied);
        }
    }

    /// Records a character set designated by an ECI segment. The first designation replaces
    /// whatever the modes of earlier segments implied.
    fn designate(&mut self, eci: Eci) {
        if !self.designated {
            self.designated = true;
            self.ecis.clear();
        }
        self.ecis.push(eci);
    }
}

/// Decodes the data codewords of a symbol of the version with this number.
pub(super) fn decode(codewords: &[u8], version_number: u8) -> Result<Content, DecodeError> {
    let mut bits = BitSource::new(codewords);
    let mut output = Output {
        bytes: Vec::with_capacity(codewords.len()),
        ..Output::default()
    };
    let mut modes = Vec::new();
    let mut structured_append = None;
    let mut ai_flag = AiFlag::None;

    while !at_end(&bits) {
        let indicator = read(&mut bits, Mode::INDICATOR_BITS)?;
        let mode = Mode::from_indicator(indicator).ok_or(DecodeError::UnknownMode)?;
        if !modes.contains(&mode) {
            modes.push(mode);
        }

        match mode {
            Mode::Numeric => {
                let count = character_count(&mut bits, mode, version_number)?;
                numeric(&mut bits, count, &mut output)?;
            }
            Mode::Alphanumeric => {
                let count = character_count(&mut bits, mode, version_number)?;
                alphanumeric(&mut bits, count, ai_flag != AiFlag::None, &mut output)?;
            }
            Mode::Byte => {
                let count = character_count(&mut bits, mode, version_number)?;
                output.begin_segment(Eci::Unknown);
                for _ in 0..count {
                    let [.., byte] = read(&mut bits, 8)?.to_be_bytes();
                    output.bytes.push(byte);
                }
            }
            Mode::Kanji => {
                let count = character_count(&mut bits, mode, version_number)?;
                output.begin_segment(Eci::ShiftJis);
                double_byte(&mut bits, count, &KANJI, &mut output.bytes)?;
            }
            Mode::Hanzi => {
                const GB2312: u32 = 1;
                if read(&mut bits, 4)? != GB2312 {
                    return Err(DecodeError::UnsupportedHanziSubset);
                }
                let count = character_count(&mut bits, mode, version_number)?;
                output.begin_segment(Eci::Gb18030);
                double_byte(&mut bits, count, &HANZI, &mut output.bytes)?;
            }
            Mode::Eci => output.designate(eci_designator(&mut bits)?),
            // the header leads the symbol
            Mode::StructuredAppend => {
                if output.has_data
                    || output.designated
                    || ai_flag != AiFlag::None
                    || structured_append.is_some()
                {
                    return Err(DecodeError::MisplacedStructuredAppend);
                }
                let [.., header, parity] = read(&mut bits, 16)?.to_be_bytes();
                let (index, count) = (header >> 4, header & 0x0F);
                if index > count {
                    return Err(DecodeError::InvalidStructuredAppend);
                }
                structured_append = Some(StructuredAppend {
                    index,
                    count,
                    parity,
                });
            }
            // a symbol has one FNC1 marker at most, ahead of its data
            Mode::Fnc1FirstPosition => {
                if output.has_data || ai_flag != AiFlag::None {
                    return Err(DecodeError::MisplacedFnc1);
                }
                ai_flag = AiFlag::Gs1;
            }
            Mode::Fnc1SecondPosition => {
                if output.has_data || ai_flag != AiFlag::None {
                    return Err(DecodeError::MisplacedFnc1);
                }
                application_indicator(read(&mut bits, 8)?, &mut output.bytes)?;
                ai_flag = AiFlag::Aim;
            }
        }
    }

    // the even modifiers are those of a symbol that designates character sets
    let modifier = match (ai_flag, output.designated) {
        (AiFlag::None, false) => '1',
        (AiFlag::None, true) => '2',
        (AiFlag::Gs1, false) => '3',
        (AiFlag::Gs1, true) => '4',
        (AiFlag::Aim, false) => '5',
        (AiFlag::Aim, true) => '6',
    };

    Ok(Content {
        bytes: output.bytes,
        ecis: output.ecis,
        modes,
        structured_append,
        symbology: SymbologyIdentifier {
            code: 'Q',
            modifier,
            ai_flag,
        },
    })
}

/// Whether the data has ended: with a terminator of four zero bits, or fewer where the
/// symbol has no room for four, or with the stream itself.
fn at_end(bits: &BitSource<'_>) -> bool {
    (1..=Mode::INDICATOR_BITS)
        .rev()
        .find_map(|width| bits.peek(width))
        .is_none_or(|rest| rest == 0)
}

fn read(bits: &mut BitSource<'_>, count: u32) -> Result<u32, DecodeError> {
    bits.read(count).ok_or(DecodeError::UnexpectedEnd)
}

/// Reads the number of characters in a segment of a mode that has characters.
fn character_count(
    bits: &mut BitSource<'_>,
    mode: Mode,
    version_number: u8,
) -> Result<u32, DecodeError> {
    let width = mode
        .character_count_bits(version_number)
        .ok_or(DecodeError::UnknownMode)?;
    read(bits, width)
}

/// Appends `value` in decimal, `digits` digits wide.
fn push_decimal(bytes: &mut Vec<u8>, value: u32, digits: u32) {
    for place in (0..digits).rev() {
        let digit = value / 10_u32.pow(place) % 10;
        // lossless: below ten
        bytes.push(b'0' + digit as u8);
    }
}

/// Digits come in groups of three in ten bits; a last group of two takes seven bits and a
/// last single digit four.
fn numeric(bits: &mut BitSource<'_>, count: u32, output: &mut Output) -> Result<(), DecodeError> {
    output.begin_segment(Eci::Iso8859_1);
    let mut left = count;
    while left > 0 {
        let digits = left.min(3);
        let value = read(bits, 3 * digits + 1)?;
        if value >= 10_u32.pow(digits) {
            return Err(DecodeError::InvalidDigits);
        }
        push_decimal(&mut output.bytes, value, digits);
        left -= digits;
    }
    Ok(())
}

/// Characters come in pairs in eleven bits; a last single character takes six.
///
/// In data that follows an application identifier scheme, `%` stands for the group
/// separator and `%%` for a percent sign.
fn alphanumeric(
    bits: &mut BitSource<'_>,
    count: u32,
    escape_percent: bool,
    output: &mut Output,
) -> Result<(), DecodeError> {
    fn character(value: u32) -> Result<u8, DecodeError> {
        usize::try_from(value)
            .ok()
            .and_then(|index| ALPHANUMERIC.get(index))
            .copied()
            .ok_or(DecodeError::InvalidAlphanumeric)
    }

    output.begin_segment(Eci::Iso8859_1);
    let start = output.bytes.len();
    for _ in 0..count / 2 {
        let pair = read(bits, 11)?;
        output.bytes.push(character(pair / 45)?);
        output.bytes.push(character(pair % 45)?);
    }
    if count % 2 == 1 {
        output.bytes.push(character(read(bits, 6)?)?);
    }

    if escape_percent {
        let mut characters = output.bytes.split_off(start).into_iter().peekable();
        while let Some(character) = characters.next() {
            output.bytes.push(match character {
                b'%' if characters.next_if_eq(&b'%').is_some() => b'%',
                b'%' => GROUP_SEPARATOR,
                other => other,
            });
        }
    }
    Ok(())
}

/// How a double-byte character set is packed into thirteen bits a character: the two bytes
/// of a character, less an offset that depends on its range, are combined as
/// `high * multiplier + low`.
struct DoubleByte {
    multiplier: u32,
    /// Combined values below this belong to the lower range of characters.
    upper_range: u32,
    lower_offset: u32,
    upper_offset: u32,
}

/// Shift JIS: characters from 0x8140 to 0x9FFC and from 0xE040 to 0xEBBF.
const KANJI: DoubleByte = DoubleByte {
    multiplier: 0xC0,
    upper_range: 0x1F00,
    lower_offset: 0x8140,
    upper_offset: 0xC140,
};

/// GB 2312: characters from 0xA1A1 to 0xAAFE and from 0xB0A1 to 0xFAFE.
const HANZI: DoubleByte = DoubleByte {
    multiplier: 0x60,
    upper_range: 0x0A00,
    lower_offset: 0xA1A1,
    upper_offset: 0xA6A1,
};

fn double_byte(
    bits: &mut BitSource<'_>,
    count: u32,
    packing: &DoubleByte,
    bytes: &mut Vec<u8>,
) -> Result<(), DecodeError> {
    for _ in 0..count {
        let packed = read(bits, 13)?;
        let combined = ((packed / packing.multiplier) << 8) | (packed % packing.multiplier);
        let offset = if combined < packing.upper_range {
            packing.lower_offset
        } else {
            packing.upper_offset
        };
        // thirteen bits never reach past two bytes
        let [.., high, low] = (combined + offset).to_be_bytes();
        bytes.extend([high, low]);
    }
    Ok(())
}

/// Reads the assignment number of an ECI segment: one, two or three bytes, the length
/// given by the leading bits of the first.
///
/// A number may come in more bytes than it needs: ISO/IEC 18004:2015, 7.4.2.2 prefers the
/// shortest form and allows the others. ZXing and zxing-cpp turn the longer forms down.
fn eci_designator(bits: &mut BitSource<'_>) -> Result<Eci, DecodeError> {
    let first = read(bits, 8)?;
    let number = if first & 0x80 == 0 {
        first
    } else if first & 0xC0 == 0x80 {
        ((first & 0x3F) << 8) | read(bits, 8)?
    } else if first & 0xE0 == 0xC0 {
        ((first & 0x1F) << 16) | read(bits, 16)?
    } else {
        return Err(DecodeError::InvalidEci);
    };
    Eci::from_assignment_number(number).ok_or(DecodeError::InvalidEci)
}

/// Appends the application indicator that follows FNC1 in second position: two digits,
/// given as their value, or a letter, given as its code plus 100.
fn application_indicator(value: u32, bytes: &mut Vec<u8>) -> Result<(), DecodeError> {
    match value {
        0..=99 => push_decimal(bytes, value, 2),
        165..=190 | 197..=222 => {
            let [.., letter] = (value - 100).to_be_bytes();
            bytes.push(letter);
        }
        _ => return Err(DecodeError::InvalidApplicationIndicator),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Content, decode};
    use crate::{
        qr::{DecodeError, Eci, Mode},
        symbol::{AiFlag, StructuredAppend},
    };

    /// Builds a bit stream, most significant bit first.
    #[derive(Default)]
    struct Stream {
        bits: Vec<bool>,
    }

    impl Stream {
        fn new() -> Self {
            Self::default()
        }

        /// Appends the low `width` bits of `value`.
        fn push(mut self, value: u32, width: u32) -> Self {
            assert!(
                width == 32 || value >> width == 0,
                "{value} in {width} bits"
            );
            self.bits
                .extend((0..width).rev().map(|bit| value >> bit & 1 == 1));
            self
        }

        fn bytes(self, bytes: &[u8]) -> Self {
            bytes
                .iter()
                .fold(self, |stream, &byte| stream.push(u32::from(byte), 8))
        }

        /// The stream in whole bytes, filled up with zero bits.
        fn finish(self) -> Vec<u8> {
            self.bits
                .chunks(8)
                .map(|chunk| {
                    chunk
                        .iter()
                        .enumerate()
                        .fold(0, |byte, (index, &bit)| byte | u8::from(bit) << (7 - index))
                })
                .collect()
        }

        fn decode(self, version: u8) -> Result<Content, DecodeError> {
            decode(&self.finish(), version)
        }
    }

    const NUMERIC: u32 = 0b0001;
    const ALPHANUMERIC: u32 = 0b0010;
    const STRUCTURED_APPEND: u32 = 0b0011;
    const BYTE: u32 = 0b0100;
    const FNC1_FIRST: u32 = 0b0101;
    const ECI: u32 = 0b0111;
    const KANJI: u32 = 0b1000;
    const FNC1_SECOND: u32 = 0b1001;
    const HANZI: u32 = 0b1101;

    #[test]
    fn empty_stream_is_an_empty_symbol() {
        for codewords in [&[][..], &[0], &[0, 0, 0], &[0x0F, 0xFF]] {
            let content = decode(codewords, 1).expect("an empty symbol");
            assert_eq!(content.bytes, []);
            assert_eq!(content.modes, []);
            assert_eq!(content.ecis, []);
            assert_eq!(content.structured_append, None);
            assert_eq!(content.symbology.to_string(), "]Q1");
            assert_eq!(content.symbology.ai_flag, AiFlag::None);
        }
    }

    #[test]
    fn numeric_digits_come_in_groups_of_three() {
        // the example of ISO/IEC 18004:2006, 6.4.3: 01234567
        let content = Stream::new()
            .push(NUMERIC, 4)
            .push(8, 10)
            .push(12, 10)
            .push(345, 10)
            .push(67, 7)
            .decode(1)
            .expect("digits");
        assert_eq!(content.bytes, b"01234567");
        assert_eq!(content.modes, [Mode::Numeric]);
        assert_eq!(content.ecis, [Eci::Iso8859_1]);

        let seven = Stream::new()
            .push(NUMERIC, 4)
            .push(7, 10)
            .push(0, 10)
            .push(999, 10)
            .push(5, 4);
        assert_eq!(seven.decode(1).expect("digits").bytes, b"0009995");
        let none = Stream::new().push(NUMERIC, 4).push(0, 10);
        assert_eq!(none.decode(1).expect("no digits").bytes, b"");
    }

    #[test]
    fn numeric_groups_beyond_their_digits_are_rejected() {
        for (count, value, width) in [(3, 1000, 10), (3, 1023, 10), (2, 100, 7), (1, 10, 4)] {
            let stream = Stream::new()
                .push(NUMERIC, 4)
                .push(count, 10)
                .push(value, width);
            assert_eq!(stream.decode(1), Err(DecodeError::InvalidDigits));
        }
    }

    #[test]
    fn alphanumeric_characters_come_in_pairs() {
        // the example of ISO/IEC 18004:2006, 6.4.4: AC-42
        let content = Stream::new()
            .push(ALPHANUMERIC, 4)
            .push(5, 9)
            .push(10 * 45 + 12, 11)
            .push(41 * 45 + 4, 11)
            .push(2, 6)
            .decode(1)
            .expect("characters");
        assert_eq!(content.bytes, b"AC-42");
        assert_eq!(content.modes, [Mode::Alphanumeric]);
        assert_eq!(content.ecis, [Eci::Iso8859_1]);

        // every character, by its value
        let all = (0..45).fold(
            Stream::new().push(ALPHANUMERIC, 4).push(45, 9),
            |stream, v| {
                if v % 2 == 0 && v < 44 {
                    stream.push(v * 45 + v + 1, 11)
                } else if v == 44 {
                    stream.push(v, 6)
                } else {
                    stream
                }
            },
        );
        assert_eq!(
            all.decode(1).expect("characters").bytes,
            b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"
        );
    }

    #[test]
    fn alphanumeric_values_without_a_character_are_rejected() {
        let pair = Stream::new()
            .push(ALPHANUMERIC, 4)
            .push(2, 9)
            .push(45 * 45, 11);
        assert_eq!(pair.decode(1), Err(DecodeError::InvalidAlphanumeric));
        let single = Stream::new().push(ALPHANUMERIC, 4).push(1, 9).push(45, 6);
        assert_eq!(single.decode(1), Err(DecodeError::InvalidAlphanumeric));
    }

    /// An alphanumeric segment holding `text`.
    fn alphanumeric_segment(stream: Stream, text: &str) -> Stream {
        let value = |character: u8| {
            let index = super::ALPHANUMERIC
                .iter()
                .position(|&known| known == character)
                .expect("an alphanumeric character");
            u32::try_from(index).expect("a small index")
        };
        let count = u32::try_from(text.len()).expect("a short text");
        text.as_bytes().chunks(2).fold(
            stream.push(ALPHANUMERIC, 4).push(count, 9),
            |stream, pair| match *pair {
                [first, second] => stream.push(value(first) * 45 + value(second), 11),
                [single] => stream.push(value(single), 6),
                _ => unreachable!("chunks of two"),
            },
        )
    }

    #[test]
    fn percent_is_plain_without_an_application_identifier_scheme() {
        let content = alphanumeric_segment(Stream::new(), "A%B%%C%")
            .decode(1)
            .expect("characters");
        assert_eq!(content.bytes, b"A%B%%C%");
    }

    #[test]
    fn percent_separates_fields_in_gs1_data() {
        let stream = alphanumeric_segment(Stream::new().push(FNC1_FIRST, 4), "A%B%%C%");
        let content = stream.decode(1).expect("characters");
        assert_eq!(content.bytes, b"A\x1DB%C\x1D");
        assert_eq!(content.symbology.to_string(), "]Q3");
        assert_eq!(content.symbology.ai_flag, AiFlag::Gs1);
        assert_eq!(content.modes, [Mode::Fnc1FirstPosition, Mode::Alphanumeric]);

        // an odd run of percent signs ends in a separator; segments are unescaped one by one
        let stream = alphanumeric_segment(Stream::new().push(FNC1_FIRST, 4), "%%%");
        let stream = alphanumeric_segment(stream, "%");
        assert_eq!(stream.decode(1).expect("characters").bytes, b"%\x1D\x1D");

        // other modes are left alone
        let stream = Stream::new()
            .push(FNC1_FIRST, 4)
            .push(BYTE, 4)
            .push(2, 8)
            .bytes(b"%%");
        assert_eq!(stream.decode(1).expect("bytes").bytes, b"%%");
    }

    #[test]
    fn bytes_are_taken_as_they_are() {
        let data = [0x00, 0xFF, b'a', 0x80, 0x1D];
        let content = Stream::new()
            .push(BYTE, 4)
            .push(5, 8)
            .bytes(&data)
            .decode(9)
            .expect("bytes");
        assert_eq!(content.bytes, data);
        assert_eq!(content.modes, [Mode::Byte]);
        assert_eq!(content.ecis, [Eci::Unknown]);
    }

    #[test]
    fn character_counts_are_as_wide_as_the_version_says() {
        for (version, width) in [(9, 8), (10, 16), (26, 16), (27, 16), (40, 16)] {
            let stream = Stream::new().push(BYTE, 4).push(3, width).bytes(b"abc");
            assert_eq!(stream.decode(version).expect("bytes").bytes, b"abc");
        }
        for (version, width) in [(9, 10), (10, 12), (26, 12), (27, 14)] {
            let stream = Stream::new().push(NUMERIC, 4).push(1, width).push(7, 4);
            assert_eq!(stream.decode(version).expect("a digit").bytes, b"7");
        }
        for (version, width) in [(9, 9), (10, 11), (26, 11), (27, 13)] {
            let stream = Stream::new()
                .push(ALPHANUMERIC, 4)
                .push(1, width)
                .push(35, 6);
            assert_eq!(stream.decode(version).expect("a letter").bytes, b"Z");
        }
        for (version, width) in [(9, 8), (10, 10), (26, 10), (27, 12)] {
            let stream = Stream::new().push(KANJI, 4).push(1, width).push(0, 13);
            assert_eq!(stream.decode(version).expect("kanji").bytes, [0x81, 0x40]);
        }
    }

    #[test]
    fn kanji_are_unpacked_to_shift_jis() {
        // the examples of ISO/IEC 18004:2006, 6.4.6, and the ends of both ranges
        let content = Stream::new()
            .push(KANJI, 4)
            .push(6, 8)
            .push(0x0D9F, 13)
            .push(0x1AAA, 13)
            .push(0x0000, 13)
            .push(0x1E * 0xC0 + 0xBC, 13)
            .push(0x1740, 13)
            .push(0x1FFF, 13)
            .decode(1)
            .expect("kanji");
        assert_eq!(
            content.bytes,
            [
                0x93, 0x5F, 0xE4, 0xAA, 0x81, 0x40, 0x9F, 0xFC, 0xE0, 0x40, 0xEB, 0xBF
            ]
        );
        assert_eq!(content.modes, [Mode::Kanji]);
        assert_eq!(content.ecis, [Eci::ShiftJis]);
    }

    #[test]
    fn hanzi_are_unpacked_to_gb2312() {
        let content = Stream::new()
            .push(HANZI, 4)
            .push(1, 4)
            .push(4, 8)
            .push(0, 13)
            .push(0x09 * 0x60 + 0x5D, 13)
            .push(0x0A * 0x60, 13)
            .push(0x54 * 0x60 + 0x5D, 13)
            .decode(1)
            .expect("hanzi");
        assert_eq!(
            content.bytes,
            [0xA1, 0xA1, 0xAA, 0xFE, 0xB0, 0xA1, 0xFA, 0xFE]
        );
        assert_eq!(content.modes, [Mode::Hanzi]);
        assert_eq!(content.ecis, [Eci::Gb18030]);
    }

    #[test]
    fn hanzi_of_another_subset_are_rejected() {
        for subset in [0, 2, 15] {
            let stream = Stream::new()
                .push(HANZI, 4)
                .push(subset, 4)
                .push(1, 8)
                .push(0, 13);
            assert_eq!(stream.decode(1), Err(DecodeError::UnsupportedHanziSubset));
        }
    }

    /// A symbol that designates the character set numbered `number`, encoded in as many
    /// bytes as given, ahead of one byte of data.
    fn designated(number: u32, bytes: u32) -> Stream {
        let stream = Stream::new().push(ECI, 4);
        let stream = match bytes {
            1 => stream.push(number, 8),
            2 => stream.push(0b10, 2).push(number, 14),
            3 => stream.push(0b110, 3).push(number, 21),
            _ => panic!("an ECI designator has one to three bytes"),
        };
        stream.push(BYTE, 4).push(1, 8).bytes(b"x")
    }

    #[test]
    fn eci_designators_have_one_to_three_bytes() {
        for (number, bytes, eci) in [
            (26, 1, Eci::Utf8),
            (26, 2, Eci::Utf8),
            (26, 3, Eci::Utf8),
            (3, 1, Eci::Iso8859_1),
            (127, 1, Eci::Unknown),
            (899, 2, Eci::Binary),
            (16_383, 2, Eci::Unknown),
            (899, 3, Eci::Binary),
            (999_999, 3, Eci::Unknown),
        ] {
            let content = designated(number, bytes).decode(1).expect("a designator");
            assert_eq!(content.ecis, [eci], "{number} in {bytes} bytes");
            assert_eq!(content.bytes, b"x");
            assert_eq!(content.modes, [Mode::Eci, Mode::Byte]);
        }
    }

    /// The character set numbered 170 used to be reported as number 27.
    #[test]
    fn eci_170_is_reported_as_itself() {
        let content = designated(170, 2).decode(1).expect("a designator");
        assert_eq!(content.ecis, [Eci::Iso646Inv]);
        assert_eq!(content.ecis[0].to_string(), "170");
    }

    #[test]
    fn symbology_modifier_tells_the_format_and_whether_character_sets_are_designated() {
        let eci = |stream: Stream| stream.push(ECI, 4).push(26, 8);
        let gs1 = || Stream::new().push(FNC1_FIRST, 4);
        let aim = || Stream::new().push(FNC1_SECOND, 4).push(37, 8);
        for (stream, identifier, ai_flag) in [
            (Stream::new(), "]Q1", AiFlag::None),
            (eci(Stream::new()), "]Q2", AiFlag::None),
            (gs1(), "]Q3", AiFlag::Gs1),
            (eci(gs1()), "]Q4", AiFlag::Gs1),
            (eci(Stream::new()).push(FNC1_FIRST, 4), "]Q4", AiFlag::Gs1),
            (aim(), "]Q5", AiFlag::Aim),
            (eci(aim()), "]Q6", AiFlag::Aim),
        ] {
            let content = alphanumeric_segment(stream, "A")
                .decode(1)
                .expect("a symbol");
            assert_eq!(content.symbology.to_string(), identifier);
            assert_eq!(content.symbology.ai_flag, ai_flag, "{identifier}");
            let designates = content.modes.contains(&Mode::Eci);
            assert_eq!(designates, "246".contains(content.symbology.modifier));
        }

        // wherever the designator stands, also behind the data it does not apply to
        let late = eci(alphanumeric_segment(Stream::new(), "A"));
        let content = late.decode(1).expect("a designator");
        assert_eq!(content.symbology.to_string(), "]Q2");

        // and the bytes are as encoded: backslashes are not doubled
        let content = eci(Stream::new())
            .push(BYTE, 4)
            .push(3, 8)
            .bytes(br"a\b")
            .decode(1)
            .expect("a designator");
        assert_eq!(content.symbology.to_string(), "]Q2");
        assert_eq!(content.bytes, br"a\b");
    }

    #[test]
    fn eci_designators_out_of_range_are_rejected() {
        assert_eq!(
            designated(1_000_000, 3).decode(1),
            Err(DecodeError::InvalidEci)
        );
        assert_eq!(
            designated(0x1F_FFFF, 3).decode(1),
            Err(DecodeError::InvalidEci)
        );
        // first bytes that announce more than three bytes
        for first in [0b1110_0000, 0b1111_0000, 0xFF] {
            let stream = Stream::new().push(ECI, 4).push(first, 8).push(0, 24);
            assert_eq!(stream.decode(1), Err(DecodeError::InvalidEci));
        }
    }

    #[test]
    fn modes_imply_character_sets_until_one_is_designated() {
        let numeric = |stream: Stream| stream.push(NUMERIC, 4).push(1, 10).push(1, 4);
        let byte = |stream: Stream| stream.push(BYTE, 4).push(1, 8).bytes(b"x");
        let kanji = |stream: Stream| stream.push(KANJI, 4).push(1, 8).push(0, 13);
        let eci = |stream: Stream, number: u32| stream.push(ECI, 4).push(number, 8);

        // one entry a segment, repeats included
        let implied = byte(kanji(byte(byte(numeric(Stream::new())))));
        assert_eq!(
            implied.decode(1).expect("segments").ecis,
            [
                Eci::Iso8859_1,
                Eci::Unknown,
                Eci::Unknown,
                Eci::ShiftJis,
                Eci::Unknown
            ]
        );

        // a designation replaces what was implied before it, and nothing is implied after
        let designated = numeric(kanji(byte(eci(byte(numeric(Stream::new())), 26))));
        assert_eq!(designated.decode(1).expect("segments").ecis, [Eci::Utf8]);

        // every designation is listed, repeats included
        let twice = byte(eci(byte(eci(eci(Stream::new(), 26), 20)), 26));
        assert_eq!(
            twice.decode(1).expect("segments").ecis,
            [Eci::Utf8, Eci::ShiftJis, Eci::Utf8]
        );
    }

    #[test]
    fn application_indicator_leads_the_content() {
        for (indicator, text) in [
            (0, &b"00"[..]),
            (7, b"07"),
            (37, b"37"),
            (99, b"99"),
            (165, b"A"),
            (190, b"Z"),
            (197, b"a"),
            (222, b"z"),
        ] {
            let stream = Stream::new().push(FNC1_SECOND, 4).push(indicator, 8);
            let content = alphanumeric_segment(stream, "1%2")
                .decode(1)
                .expect("an application indicator");
            assert_eq!(content.bytes, [text, b"1\x1D2"].concat(), "{indicator}");
            assert_eq!(content.symbology.to_string(), "]Q5");
            assert_eq!(content.symbology.ai_flag, AiFlag::Aim);
            assert_eq!(
                content.modes,
                [Mode::Fnc1SecondPosition, Mode::Alphanumeric]
            );
            // the indicator belongs to no segment
            assert_eq!(content.ecis, [Eci::Iso8859_1]);
        }
    }

    #[test]
    fn application_indicators_without_a_meaning_are_rejected() {
        for indicator in [100, 164, 191, 196, 223, 255] {
            let stream = Stream::new().push(FNC1_SECOND, 4).push(indicator, 8);
            assert_eq!(
                stream.decode(1),
                Err(DecodeError::InvalidApplicationIndicator),
                "{indicator}"
            );
        }
    }

    #[test]
    fn fnc1_after_data_or_another_fnc1_is_rejected() {
        let byte = |stream: Stream| stream.push(BYTE, 4).push(1, 8).bytes(b"x");
        let first = |stream: Stream| stream.push(FNC1_FIRST, 4);
        let second = |stream: Stream| stream.push(FNC1_SECOND, 4).push(37, 8);
        for (index, stream) in [
            first(byte(Stream::new())),
            second(byte(Stream::new())),
            first(first(Stream::new())),
            second(first(Stream::new())),
            first(second(Stream::new())),
            second(second(Stream::new())),
        ]
        .into_iter()
        .enumerate()
        {
            let result = byte(stream).decode(1);
            assert_eq!(result, Err(DecodeError::MisplacedFnc1), "case {index}");
        }

        // a segment of no characters is data all the same
        for (mode, count_bits) in [(NUMERIC, 10), (ALPHANUMERIC, 9), (BYTE, 8), (KANJI, 8)] {
            let empty = || Stream::new().push(mode, 4).push(0, count_bits);
            for stream in [first(empty()), second(empty())] {
                let result = byte(stream).decode(1);
                assert_eq!(result, Err(DecodeError::MisplacedFnc1), "mode {mode}");
            }
        }
        let empty = Stream::new().push(HANZI, 4).push(1, 4).push(0, 8);
        assert_eq!(first(empty).decode(1), Err(DecodeError::MisplacedFnc1));

        // headers and designators are no data
        let header = Stream::new().push(STRUCTURED_APPEND, 4).push(0, 16);
        let stream = second(header.push(ECI, 4).push(26, 8));
        assert_eq!(stream.decode(1).expect("an indicator").bytes, b"37");
        let header = Stream::new().push(STRUCTURED_APPEND, 4).push(0, 16);
        let content = first(header.push(ECI, 4).push(26, 8)).decode(1);
        assert_eq!(content.expect("a marker").symbology.ai_flag, AiFlag::Gs1);
    }

    #[test]
    fn structured_append_header_is_reported() {
        let content = Stream::new()
            .push(STRUCTURED_APPEND, 4)
            .push(2, 4)
            .push(5, 4)
            .push(0xA7, 8)
            .push(BYTE, 4)
            .push(1, 8)
            .bytes(b"x")
            .decode(1)
            .expect("a header");
        assert_eq!(
            content.structured_append,
            Some(StructuredAppend {
                index: 2,
                count: 5,
                parity: 0xA7
            })
        );
        assert_eq!(content.bytes, b"x");
        assert_eq!(content.modes, [Mode::StructuredAppend, Mode::Byte]);
        assert_eq!(content.ecis, [Eci::Unknown]);
    }

    #[test]
    fn structured_append_header_leads_the_symbol() {
        let header = |stream: Stream| stream.push(STRUCTURED_APPEND, 4).push(0, 16);
        let byte = |stream: Stream| stream.push(BYTE, 4).push(1, 8).bytes(b"x");
        for (index, stream) in [
            header(byte(Stream::new())),
            header(header(Stream::new())),
            header(Stream::new().push(ECI, 4).push(26, 8)),
            header(Stream::new().push(FNC1_FIRST, 4)),
            header(Stream::new().push(FNC1_SECOND, 4).push(37, 8)),
            // a segment of no characters is data all the same
            header(Stream::new().push(BYTE, 4).push(0, 8)),
            header(Stream::new().push(NUMERIC, 4).push(0, 10)),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                byte(stream).decode(1),
                Err(DecodeError::MisplacedStructuredAppend),
                "case {index}"
            );
        }
    }

    #[test]
    fn structured_append_position_lies_within_the_sequence() {
        let header = |index: u32, count: u32| {
            Stream::new()
                .push(STRUCTURED_APPEND, 4)
                .push(index, 4)
                .push(count, 4)
                .push(0, 8)
        };
        // the count is that of the symbols less one
        for (index, count) in [(0, 0), (3, 3), (0, 15), (15, 15)] {
            let content = header(index, count).decode(1).expect("a header");
            let part = content.structured_append.expect("a header");
            assert_eq!(u32::from(part.index), index);
            assert_eq!(u32::from(part.count), count);
        }
        for (index, count) in [(1, 0), (4, 3), (15, 14)] {
            assert_eq!(
                header(index, count).decode(1),
                Err(DecodeError::InvalidStructuredAppend),
                "{index} of {count}"
            );
        }
    }

    #[test]
    fn modes_are_listed_once_in_order_of_appearance() {
        let byte = |stream: Stream| stream.push(BYTE, 4).push(1, 8).bytes(b"x");
        let numeric = |stream: Stream| stream.push(NUMERIC, 4).push(1, 10).push(1, 4);
        let stream = numeric(byte(numeric(byte(byte(Stream::new())))));
        let content = stream.decode(1).expect("segments");
        assert_eq!(content.modes, [Mode::Byte, Mode::Numeric]);
        assert_eq!(content.bytes, b"xx1x1");
    }

    #[test]
    fn data_ends_at_the_terminator() {
        let data = Stream::new().push(BYTE, 4).push(1, 8).bytes(b"x");
        // padding codewords after the terminator are not read
        let padded = data.push(0, 4).bytes(&[0xEC, 0x11, 0xEC]);
        assert_eq!(padded.decode(1).expect("data").bytes, b"x");

        // a symbol that is full has a shorter terminator, or none
        let digit = |stream: Stream| stream.push(NUMERIC, 4).push(1, 10).push(7, 4);
        let none = digit(digit(Stream::new().push(BYTE, 4).push(1, 8).bytes(b"x")));
        assert_eq!(none.bits.len() % 8, 0);
        assert_eq!(none.decode(1).expect("data").bytes, b"x77");
        let three_bits = Stream::new()
            .push(NUMERIC, 4)
            .push(2, 10)
            .push(42, 7)
            .push(0, 3);
        assert_eq!(three_bits.decode(1).expect("data").bytes, b"42");
        let short = Stream::new()
            .push(NUMERIC, 4)
            .push(3, 10)
            .push(123, 10)
            .push(BYTE, 4)
            .push(1, 8)
            .bytes(b"x")
            .push(0, 2);
        assert_eq!(short.decode(1).expect("data").bytes, b"123x");
    }

    #[test]
    fn streams_that_break_off_are_rejected() {
        let cases = [
            // a mode indicator cut short
            Stream::new()
                .push(NUMERIC, 4)
                .push(2, 10)
                .push(42, 7)
                .push(1, 3),
            // no character count
            Stream::new().push(BYTE, 4),
            Stream::new().push(NUMERIC, 4).push(0, 4),
            // fewer characters than counted
            Stream::new().push(BYTE, 4).push(3, 8).bytes(b"ab"),
            Stream::new().push(NUMERIC, 4).push(4, 10).push(123, 10),
            Stream::new().push(ALPHANUMERIC, 4).push(3, 9).push(0, 11),
            Stream::new().push(KANJI, 4).push(2, 8).push(0, 13),
            Stream::new().push(HANZI, 4).push(1, 4).push(1, 8),
            // headers cut short
            Stream::new().push(STRUCTURED_APPEND, 4).push(1, 4),
            Stream::new().push(ECI, 4),
            Stream::new().push(ECI, 4).push(0x80, 8),
            Stream::new().push(ECI, 4).push(0xC0, 8).push(0, 8),
            Stream::new().push(FNC1_SECOND, 4),
        ];
        for (index, stream) in cases.into_iter().enumerate() {
            assert_eq!(
                stream.decode(1),
                Err(DecodeError::UnexpectedEnd),
                "case {index}"
            );
        }
    }

    #[test]
    fn unassigned_mode_indicators_are_rejected() {
        for indicator in [0x6, 0xA, 0xB, 0xC, 0xE, 0xF] {
            let stream = Stream::new().push(indicator, 4).push(0, 28);
            assert_eq!(
                stream.decode(1),
                Err(DecodeError::UnknownMode),
                "{indicator:#x}"
            );
            // also after valid data
            let stream = Stream::new()
                .push(BYTE, 4)
                .push(1, 8)
                .bytes(b"x")
                .push(indicator, 4);
            assert_eq!(
                stream.decode(1),
                Err(DecodeError::UnknownMode),
                "{indicator:#x}"
            );
        }
    }

    proptest! {
        #[test]
        fn arbitrary_streams_never_panic(
            codewords in proptest::collection::vec(any::<u8>(), 0..200),
            version in 1_u8..=40,
        ) {
            if let Ok(content) = decode(&codewords, version) {
                // numeric mode expands the most: ten bits to three bytes
                prop_assert!(content.bytes.len() <= codewords.len() * 3);
                prop_assert!(content.modes.len() <= 9);
            }
        }

        #[test]
        fn byte_segments_round_trip(
            first in proptest::collection::vec(any::<u8>(), 0..=255),
            second in proptest::collection::vec(any::<u8>(), 0..=255),
        ) {
            let count = |data: &[u8]| u32::try_from(data.len()).expect("a short segment");
            let stream = Stream::new()
                .push(BYTE, 4)
                .push(count(&first), 8)
                .bytes(&first)
                .push(BYTE, 4)
                .push(count(&second), 8)
                .bytes(&second)
                .push(0, 4);
            let content = stream.decode(1).expect("two segments");
            prop_assert_eq!(content.bytes, [first, second].concat());
        }

        #[test]
        fn numeric_segments_round_trip(digits in "[0-9]{0,60}") {
            let count = u32::try_from(digits.len()).expect("a short segment");
            let stream = digits.as_bytes().chunks(3).fold(
                Stream::new().push(NUMERIC, 4).push(count, 10),
                |stream, group| {
                    let text = std::str::from_utf8(group).expect("digits");
                    let width = [4, 7, 10][group.len() - 1];
                    stream.push(text.parse().expect("a number"), width)
                },
            );
            let content = stream.decode(1).expect("digits");
            prop_assert_eq!(content.bytes, digits.as_bytes());
        }
    }
}
