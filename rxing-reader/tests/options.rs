//! How the decode options change what is found, through the public API alone.

mod common;

use std::num::NonZeroUsize;

use common::Image;
use rxing_reader::{Binarizer, DecodeOptions, ImageError, LumaImage, QrSymbol, decode};

const SAMPLE_TEXT: &[u8] = b"jfghjghjghfkghjkghj";

fn decode_fixture(name: &str, options: DecodeOptions) -> Vec<QrSymbol> {
    let image = Image::fixture(name);
    let luma = LumaImage::new(&image.luma, image.width, image.height).expect("a whole image");
    decode(&luma, &options)
}

fn contents(symbols: &[QrSymbol]) -> Vec<&[u8]> {
    symbols.iter().map(|symbol| &symbol.bytes[..]).collect()
}

#[test]
fn default_options_read_a_clean_symbol() {
    let symbols = decode_fixture("qr_sample.png", DecodeOptions::default());
    assert_eq!(contents(&symbols), [SAMPLE_TEXT]);
}

#[test]
fn every_symbol_is_reported_unless_limited() {
    let all = decode_fixture("qr_three_codes.png", DecodeOptions::default());
    assert_eq!(all.len(), 3);

    for limit in 1..=4 {
        let options = DecodeOptions::default().max_symbols(NonZeroUsize::new(limit));
        let limited = decode_fixture("qr_three_codes.png", options);
        // the first symbols found, in the same order
        assert_eq!(limited, all[..limit.min(3)], "limit {limit}");
    }
}

#[test]
fn inverted_symbols_need_try_invert() {
    let plain = DecodeOptions::default();
    assert!(decode_fixture("qr_sample_inverted.png", plain).is_empty());
    let symbols = decode_fixture("qr_sample_inverted.png", plain.try_invert(true));
    assert_eq!(contents(&symbols), [SAMPLE_TEXT]);
    // an upright symbol is not affected
    let symbols = decode_fixture("qr_sample.png", plain.try_invert(true));
    assert_eq!(contents(&symbols), [SAMPLE_TEXT]);
}

#[test]
fn small_symbols_in_large_images_need_try_harder() {
    let plain = DecodeOptions::default();
    assert!(decode_fixture("qr_sample_small_in_canvas.png", plain).is_empty());
    let symbols = decode_fixture("qr_sample_small_in_canvas.png", plain.try_harder(true));
    assert_eq!(contents(&symbols), [SAMPLE_TEXT]);
}

#[test]
fn each_binarizer_reads_what_the_other_cannot() {
    let hybrid = DecodeOptions::default().binarizer(Binarizer::Hybrid);
    let global = DecodeOptions::default().binarizer(Binarizer::GlobalHistogram);

    // uneven lighting defeats a single threshold
    assert!(decode_fixture("qr_sample_vignetted.png", global).is_empty());
    let symbols = decode_fixture("qr_sample_vignetted.png", hybrid);
    assert_eq!(contents(&symbols), [SAMPLE_TEXT]);

    // a stylized symbol defeats local thresholds
    assert!(decode_fixture("qr-complex-2.png", hybrid).is_empty());
    let symbols = decode_fixture("qr-complex-2.png", global);
    assert_eq!(contents(&symbols), [&b"http://scnv.io/MsSv?qr=1"[..]]);
}

#[test]
fn binarizer_fallback_tries_the_other_binarizer() {
    for binarizer in [Binarizer::Hybrid, Binarizer::GlobalHistogram] {
        let options = DecodeOptions::default()
            .binarizer(binarizer)
            .binarizer_fallback(true);
        let symbols = decode_fixture("qr_sample_vignetted.png", options);
        assert_eq!(contents(&symbols), [SAMPLE_TEXT], "{binarizer:?} first");
        let symbols = decode_fixture("qr-complex-2.png", options);
        assert_eq!(
            contents(&symbols),
            [&b"http://scnv.io/MsSv?qr=1"[..]],
            "{binarizer:?} first"
        );
    }
}

#[test]
fn binarizer_fallback_changes_nothing_when_the_first_choice_succeeds() {
    for binarizer in [Binarizer::Hybrid, Binarizer::GlobalHistogram] {
        let options = DecodeOptions::default().binarizer(binarizer);
        for fixture in ["qr_sample.png", "qr_two_codes.png", "qr_code_complex.png"] {
            let without = decode_fixture(fixture, options);
            assert!(!without.is_empty(), "{fixture} with {binarizer:?}");
            let with = decode_fixture(fixture, options.binarizer_fallback(true));
            assert_eq!(with, without, "{fixture} with {binarizer:?}");
        }
    }
}

#[test]
fn images_without_a_symbol_give_nothing_whatever_the_options() {
    let thorough = DecodeOptions::default()
        .try_harder(true)
        .try_invert(true)
        .binarizer_fallback(true);
    for (width, height) in [(0, 0), (1, 1), (0, 50), (50, 0), (3, 700), (640, 480)] {
        for value in [0, 128, 255] {
            let pixels = vec![value; width * height];
            let image = LumaImage::new(pixels, width, height).expect("a whole image");
            assert!(decode(&image, &DecodeOptions::default()).is_empty());
            assert!(decode(&image, &thorough).is_empty());
        }
    }
}

#[test]
fn rgba_and_luma_images_decode_alike() {
    let image = Image::fixture("qr_sample.png");
    let rgba: Vec<u8> = image
        .luma
        .iter()
        .flat_map(|&value| [value, value, value, 0xFF])
        .collect();

    let from_rgba = LumaImage::from_rgba(&rgba, image.width, image.height).expect("four bytes");
    assert_eq!(from_rgba.data(), image.luma);
    let options = DecodeOptions::default();
    assert_eq!(contents(&decode(&from_rgba, &options)), [SAMPLE_TEXT]);

    // borrowed and owned buffers are the same image
    let owned = LumaImage::new(image.luma.clone(), image.width, image.height).expect("an image");
    assert_eq!(decode(&owned, &options), decode(&from_rgba, &options));
}

#[test]
fn buffers_that_do_not_match_the_dimensions_are_no_image() {
    assert_eq!(
        LumaImage::new(&[0_u8; 5][..], 2, 3).err(),
        Some(ImageError::LengthMismatch {
            expected: 6,
            actual: 5
        })
    );
    assert_eq!(
        LumaImage::from_rgba(&[0; 25], 2, 3).err(),
        Some(ImageError::LengthMismatch {
            expected: 24,
            actual: 25
        })
    );
    assert!(matches!(
        LumaImage::new(&[][..], usize::MAX, 2),
        Err(ImageError::DimensionsOverflow { .. })
    ));
}

#[test]
fn decoding_is_repeatable() {
    let options = DecodeOptions::default().try_harder(true).try_invert(true);
    let first = decode_fixture("qr_three_codes.png", options);
    for _ in 0..3 {
        assert_eq!(decode_fixture("qr_three_codes.png", options), first);
    }
}
