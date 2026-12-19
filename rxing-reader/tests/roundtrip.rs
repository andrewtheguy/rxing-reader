//! Round-trip tests: symbols produced by an independent encoder (the `qrcode`
//! crate) are rendered to greyscale images in memory and must decode back to
//! the exact payload and metadata.
//!
//! Where the checked-in fixtures pin a handful of real images, these cover the
//! symbol space systematically: every version and error-correction level,
//! every data mode, and the geometric variations a camera produces.

mod common;

use common::{Image, Options, decode};
use qrcode::bits::Bits;
use qrcode::{Color, EcLevel, QrCode, Version};
use rxing_reader::{AiFlag, Eci, ErrorCorrectionLevel, Mode, QrSymbol};

const EC_LEVELS: [(EcLevel, ErrorCorrectionLevel); 4] = [
    (EcLevel::L, ErrorCorrectionLevel::L),
    (EcLevel::M, ErrorCorrectionLevel::M),
    (EcLevel::Q, ErrorCorrectionLevel::Q),
    (EcLevel::H, ErrorCorrectionLevel::H),
];

/// Pixels per module and quiet-zone width used unless a test varies them.
const SCALE: usize = 3;
const QUIET_ZONE: usize = 4;

fn render(code: &QrCode, scale: usize, quiet_zone: usize) -> Image {
    let modules: Vec<bool> = code
        .to_colors()
        .into_iter()
        .map(|color| color == Color::Dark)
        .collect();
    Image::from_modules(&modules, code.width(), scale, quiet_zone)
}

/// Builds a symbol of exactly `version` from hand-assembled segments.
fn encode(version: i16, ec_level: EcLevel, segments: impl FnOnce(&mut Bits)) -> QrCode {
    let mut bits = Bits::new(Version::Normal(version));
    segments(&mut bits);
    bits.push_terminator(ec_level).expect("payload fits");
    QrCode::with_bits(bits, ec_level).expect("encode symbol")
}

/// Number of byte-mode payload bytes that fill `version` at `ec_level`.
fn byte_capacity(version: i16, ec_level: EcLevel) -> usize {
    let data_bits = Bits::new(Version::Normal(version))
        .max_len(ec_level)
        .expect("capacity");
    let header_bits = 4 + if version < 10 { 8 } else { 16 };
    (data_bits - header_bits) / 8
}

/// Deterministic, non-repeating-looking bytes covering the whole `u8` range.
fn sample_bytes(len: usize, seed: usize) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from((i * 31 + seed * 7 + (i >> 3)) % 256).expect("below 256"))
        .collect()
}

/// Decodes `image` and returns its only symbol.
fn decode_single(image: &Image, options: Options, context: &str) -> QrSymbol {
    let mut symbols = decode(image, options);
    assert_eq!(
        symbols.len(),
        1,
        "{context}: expected exactly one symbol with {}",
        options.label()
    );
    symbols.remove(0)
}

#[test]
fn every_version_and_ec_level_round_trips_at_full_capacity() {
    for version in 1..=40i16 {
        for (ec_level, expected_level) in EC_LEVELS {
            let payload = sample_bytes(
                byte_capacity(version, ec_level),
                usize::from(version.unsigned_abs()),
            );
            let code = encode(version, ec_level, |bits| {
                bits.push_byte_data(&payload).expect("push bytes");
            });
            let context = format!("version {version} level {expected_level}");
            let symbol = decode_single(
                &render(&code, SCALE, QUIET_ZONE),
                Options::DEFAULT,
                &context,
            );

            assert_eq!(symbol.bytes, payload, "{context}: payload");
            assert_eq!(i64::from(symbol.version), i64::from(version), "{context}");
            assert_eq!(symbol.error_correction_level, expected_level, "{context}");
            assert!(symbol.mask < 8, "{context}: mask {}", symbol.mask);
            assert_eq!(symbol.modes, [Mode::Byte], "{context}");
            assert_eq!(symbol.structured_append, None, "{context}");
        }
    }
}

#[test]
fn every_option_combination_decodes_a_clean_symbol() {
    let payload = b"options do not change a clean decode";
    let code = encode(4, EcLevel::M, |bits| {
        bits.push_byte_data(payload).expect("push bytes");
    });
    let image = render(&code, SCALE, QUIET_ZONE);
    for options in Options::all_combinations() {
        let symbol = decode_single(&image, options, "clean version 4 symbol");
        assert_eq!(symbol.bytes, payload, "{}", options.label());
    }
}

#[test]
fn numeric_mode_round_trips_for_every_group_remainder() {
    // Digits are packed three to a group; the last group holds 1, 2 or 3.
    for len in 1..=10usize {
        let digits: Vec<u8> = (b'0'..=b'9').cycle().skip(3).step_by(7).take(len).collect();
        let code = encode(1, EcLevel::M, |bits| {
            bits.push_numeric_data(&digits).expect("push digits");
        });
        let context = format!("{len} digit(s)");
        let symbol = decode_single(
            &render(&code, SCALE, QUIET_ZONE),
            Options::DEFAULT,
            &context,
        );
        assert_eq!(symbol.bytes, digits, "{context}");
        assert_eq!(symbol.modes, [Mode::Numeric], "{context}");
    }
}

#[test]
fn numeric_mode_preserves_leading_zeros() {
    let digits = b"000100020003000";
    let code = encode(1, EcLevel::L, |bits| {
        bits.push_numeric_data(digits).expect("push digits");
    });
    let symbol = decode_single(&render(&code, SCALE, QUIET_ZONE), Options::DEFAULT, "zeros");
    assert_eq!(symbol.bytes, digits);
}

#[test]
fn alphanumeric_mode_round_trips_the_whole_charset() {
    // All 45 characters, as an odd-length and an even-length payload so both
    // the pair path and the single trailing character are exercised.
    let charset = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    for payload in [&charset[..], &charset[..44]] {
        let code = encode(3, EcLevel::L, |bits| {
            bits.push_alphanumeric_data(payload).expect("push text");
        });
        let context = format!("{} characters", payload.len());
        let symbol = decode_single(
            &render(&code, SCALE, QUIET_ZONE),
            Options::DEFAULT,
            &context,
        );
        assert_eq!(symbol.bytes, payload, "{context}");
        assert_eq!(symbol.modes, [Mode::Alphanumeric], "{context}");
    }
}

#[test]
fn kanji_mode_yields_the_original_shift_jis_bytes() {
    // 0x8140 and 0x9FFC bound the low range, 0xE040 and 0xEBBF the high range.
    let shift_jis: &[u8] = &[
        0x81, 0x40, 0x93, 0x5F, 0x9F, 0xFC, 0xE0, 0x40, 0xE4, 0xAA, 0xEB, 0xBF,
    ];
    let code = encode(2, EcLevel::M, |bits| {
        bits.push_kanji_data(shift_jis).expect("push kanji");
    });
    let symbol = decode_single(&render(&code, SCALE, QUIET_ZONE), Options::DEFAULT, "kanji");
    assert_eq!(symbol.bytes, shift_jis);
    assert_eq!(symbol.modes, [Mode::Kanji]);
}

#[test]
fn mixed_segments_concatenate_in_order_and_report_each_mode_once() {
    let code = encode(5, EcLevel::Q, |bits| {
        bits.push_numeric_data(b"0123456").expect("numeric");
        bits.push_alphanumeric_data(b"ABC-XYZ")
            .expect("alphanumeric");
        bits.push_byte_data(b"lower case").expect("byte");
        bits.push_numeric_data(b"89").expect("numeric again");
        bits.push_kanji_data(&[0x93, 0x5F]).expect("kanji");
    });
    let symbol = decode_single(&render(&code, SCALE, QUIET_ZONE), Options::DEFAULT, "mixed");
    let mut expected = b"0123456ABC-XYZlower case89".to_vec();
    expected.extend_from_slice(&[0x93, 0x5F]);
    assert_eq!(symbol.bytes, expected);
    assert_eq!(
        symbol.modes,
        [Mode::Numeric, Mode::Alphanumeric, Mode::Byte, Mode::Kanji]
    );
}

#[test]
fn eci_designator_is_reported_and_leaves_the_bytes_untouched() {
    let utf8 = "ECI: żółć ☃".as_bytes();
    let code = encode(3, EcLevel::M, |bits| {
        bits.push_eci_designator(26).expect("eci");
        bits.push_byte_data(utf8).expect("push bytes");
    });
    let symbol = decode_single(&render(&code, SCALE, QUIET_ZONE), Options::DEFAULT, "eci");
    assert_eq!(symbol.bytes, utf8);
    assert_eq!(symbol.modes, [Mode::Eci, Mode::Byte]);
    assert_eq!(symbol.ecis, [Eci::Utf8]);
    assert_eq!(symbol.symbology.to_string(), "]Q2");
}

#[test]
fn fnc1_in_first_position_marks_the_symbol_as_gs1() {
    // In GS1 mode an alphanumeric `%` is the group separator and `%%` a
    // literal percent sign.
    let code = encode(4, EcLevel::M, |bits| {
        bits.push_fnc1_first_position().expect("fnc1");
        bits.push_alphanumeric_data(b"01049123451234591597033130128%10ABC%%D")
            .expect("push text");
    });
    let symbol = decode_single(&render(&code, SCALE, QUIET_ZONE), Options::DEFAULT, "gs1");
    assert_eq!(symbol.bytes, b"01049123451234591597033130128\x1d10ABC%D");
    assert_eq!(symbol.symbology.ai_flag, AiFlag::Gs1);
    assert_eq!(symbol.symbology.modifier, '3');
    assert_eq!(symbol.modes, [Mode::Fnc1FirstPosition, Mode::Alphanumeric]);
}

#[test]
fn fnc1_in_second_position_prefixes_the_application_indicator() {
    for (indicator, prefix) in [(37u8, &b"37"[..]), (5, b"05"), (b'a' + 100, b"a")] {
        let code = encode(1, EcLevel::L, |bits| {
            bits.push_fnc1_second_position(indicator).expect("fnc1");
            bits.push_alphanumeric_data(b"AA1234").expect("push text");
        });
        let context = format!("indicator {indicator}");
        let symbol = decode_single(
            &render(&code, SCALE, QUIET_ZONE),
            Options::DEFAULT,
            &context,
        );
        assert_eq!(symbol.bytes, [prefix, b"AA1234"].concat(), "{context}");
        assert_eq!(symbol.symbology.ai_flag, AiFlag::Aim, "{context}");
        assert_eq!(symbol.symbology.modifier, '5', "{context}");
    }
}

/// Versions spanning the structural cases: no alignment pattern (1), one (2),
/// version information present (7), and progressively denser grids.
const GEOMETRY_VERSIONS: [i16; 6] = [1, 2, 7, 14, 25, 40];

fn geometry_sample(version: i16) -> (QrCode, Vec<u8>) {
    let payload = sample_bytes(byte_capacity(version, EcLevel::M) / 2, 3);
    let code = encode(version, EcLevel::M, |bits| {
        bits.push_byte_data(&payload).expect("push bytes");
    });
    (code, payload)
}

#[test]
fn symbols_decode_in_all_four_rotations() {
    for version in GEOMETRY_VERSIONS {
        let (code, payload) = geometry_sample(version);
        let mut image = render(&code, SCALE, QUIET_ZONE);
        for quarter_turns in 0..4 {
            let context = format!("version {version} rotated {}°", quarter_turns * 90);
            let symbol = decode_single(&image, Options::DEFAULT, &context);
            assert_eq!(symbol.bytes, payload, "{context}");
            image = image.rotated_cw();
        }
    }
}

#[test]
fn mirrored_symbols_decode() {
    for version in GEOMETRY_VERSIONS {
        let (code, payload) = geometry_sample(version);
        let image = render(&code, SCALE, QUIET_ZONE).mirrored();
        let context = format!("version {version} mirrored");
        let symbol = decode_single(&image, Options::DEFAULT, &context);
        assert_eq!(symbol.bytes, payload, "{context}");
    }
}

#[test]
fn symbols_decode_across_module_sizes() {
    for version in GEOMETRY_VERSIONS {
        let (code, payload) = geometry_sample(version);
        for scale in [2, 3, 4, 5, 8] {
            let context = format!("version {version} at {scale} px per module");
            let symbol = decode_single(
                &render(&code, scale, QUIET_ZONE),
                Options::DEFAULT,
                &context,
            );
            assert_eq!(symbol.bytes, payload, "{context}");
        }
    }
}

#[test]
fn inverted_symbols_decode_only_with_try_invert() {
    for version in GEOMETRY_VERSIONS {
        let (code, payload) = geometry_sample(version);
        let image = render(&code, SCALE, QUIET_ZONE).inverted();

        assert!(
            decode(&image, Options::DEFAULT).is_empty(),
            "version {version}: light-on-dark must not decode without try_invert"
        );
        let options = Options {
            try_invert: true,
            ..Options::DEFAULT
        };
        let context = format!("version {version} inverted");
        let symbol = decode_single(&image, options, &context);
        assert_eq!(symbol.bytes, payload, "{context}");
    }
}

#[test]
fn several_symbols_in_one_image_are_all_found() {
    let payloads: [&[u8]; 3] = [b"first symbol", b"SECOND-SYMBOL", b"0123456789"];
    let codes: Vec<QrCode> = payloads
        .iter()
        .map(|payload| {
            QrCode::with_version(payload, Version::Normal(3), EcLevel::M).expect("encode")
        })
        .collect();
    let tiles: Vec<Image> = codes
        .iter()
        .map(|code| render(code, SCALE, QUIET_ZONE))
        .collect();
    let tile = tiles[0].width;
    let mut canvas = Image::filled(tile * 2, tile * 2, 255);
    canvas.paste(&tiles[0], 0, 0);
    canvas.paste(&tiles[1], tile, 0);
    canvas.paste(&tiles[2], 0, tile);

    let mut found: Vec<Vec<u8>> = decode(&canvas, Options::DEFAULT)
        .into_iter()
        .map(|symbol| symbol.bytes)
        .collect();
    found.sort();
    let mut expected: Vec<Vec<u8>> = payloads.iter().map(|payload| payload.to_vec()).collect();
    expected.sort();
    assert_eq!(found, expected);

    for cap in 1..=3 {
        let options = Options {
            max_symbols: Some(cap),
            ..Options::DEFAULT
        };
        let capped = decode(&canvas, options);
        assert_eq!(capped.len(), cap, "max_symbols = {cap}");
        for symbol in capped {
            assert!(expected.contains(&symbol.bytes), "max_symbols = {cap}");
        }
    }
}

#[test]
fn images_without_a_symbol_yield_nothing() {
    let blank_light = Image::filled(120, 90, 255);
    let blank_dark = Image::filled(120, 90, 0);
    let single_pixel = Image::filled(1, 1, 128);
    let mut stripes = Image::filled(96, 96, 255);
    for y in 0..96 {
        for x in (0..96).filter(|x| (x / 4) % 2 == 0) {
            stripes.set(x, y, 0);
        }
    }
    for (name, image) in [
        ("light", &blank_light),
        ("dark", &blank_dark),
        ("single pixel", &single_pixel),
        ("stripes", &stripes),
    ] {
        for options in Options::all_combinations() {
            assert!(
                decode(image, options).is_empty(),
                "{name} image with {}",
                options.label()
            );
        }
    }
}
