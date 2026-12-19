//! Property tests for the decoder's behaviour on hostile and damaged input.
//!
//! A reader is fed whatever a camera or an upload hands it, so for every
//! image — however malformed — it must return (never panic, never loop) and,
//! for a damaged but recoverable symbol, must return either the true payload
//! or nothing.

mod common;

use std::time::Duration;

use common::{Image, Options, decode_within};
use proptest::prelude::*;
use qrcode::{Color, EcLevel, QrCode, Version};

/// Generous bound for one decode of the small images generated here; a
/// healthy decode takes milliseconds.
const DEADLINE: Duration = Duration::from_secs(20);

fn options() -> impl Strategy<Value = Options> {
    (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(try_harder, try_invert, hybrid)| {
        Options {
            try_harder,
            try_invert,
            hybrid,
            max_symbols: None,
        }
    })
}

/// Arbitrary pixels: no structure at all.
fn noise_image() -> impl Strategy<Value = Image> {
    (1usize..=48, 1usize..=48).prop_flat_map(|(width, height)| {
        proptest::collection::vec(any::<u8>(), width * height)
            .prop_map(move |luma| Image::new(luma, width, height))
    })
}

/// Random black/white cells a few pixels wide: hard edges and run lengths in
/// the range the finder-pattern scan reacts to.
fn blocky_image() -> impl Strategy<Value = Image> {
    (2usize..=40, 2usize..=40, 1usize..=4).prop_flat_map(|(cols, rows, cell)| {
        proptest::collection::vec(any::<bool>(), cols * rows)
            .prop_map(move |cells| Image::from_modules_rect(&cells, cols, rows, cell))
    })
}

/// A 1:1:3:1:1 finder pattern drawn with `module` pixels per module.
fn draw_finder(image: &mut Image, left: usize, top: usize, module: usize) {
    for my in 0..7 {
        for mx in 0..7 {
            let ring = mx.min(my).min(6 - mx).min(6 - my);
            let dark = ring != 1;
            for y in top + my * module..top + (my + 1) * module {
                for x in left + mx * module..left + (mx + 1) * module {
                    if x < image.width && y < image.height {
                        image.set(x, y, if dark { 0 } else { 255 });
                    }
                }
            }
        }
    }
}

/// Finder patterns of assorted sizes scattered over noise or a blank canvas:
/// enough to get candidates past detection and into grid sampling without
/// there being a real symbol.
fn fake_finders_image() -> impl Strategy<Value = Image> {
    (
        40usize..=160,
        40usize..=160,
        proptest::collection::vec((0usize..160, 0usize..160, 1usize..=5), 3..=7),
        any::<bool>(),
        any::<u64>(),
    )
        .prop_map(|(width, height, finders, speckle, seed)| {
            let mut image = Image::filled(width, height, 255);
            if speckle {
                let mut state = seed | 1;
                for value in &mut image.luma {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    if state % 11 == 0 {
                        *value = 0;
                    }
                }
            }
            for (x, y, module) in finders {
                draw_finder(&mut image, x % width, y % height, module);
            }
            image
        })
}

fn valid_symbol() -> impl Strategy<Value = (Vec<u8>, Image)> {
    (
        proptest::collection::vec(any::<u8>(), 1..=40),
        1usize..=4,
        prop_oneof![
            Just(EcLevel::L),
            Just(EcLevel::M),
            Just(EcLevel::Q),
            Just(EcLevel::H)
        ],
    )
        .prop_map(|(payload, scale, level)| {
            let code = QrCode::with_version(&payload, Version::Normal(6), level)
                .expect("40 bytes fit version 6 at every level");
            let modules: Vec<bool> = code
                .to_colors()
                .into_iter()
                .map(|color| color == Color::Dark)
                .collect();
            let image = Image::from_modules(&modules, code.width(), scale + 1, 4);
            (payload, image)
        })
}

/// The given fraction, from 0 to 1, of `size`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a fraction of a size is a size, and its whole part is what is wanted"
)]
fn part_of(size: usize, fraction: f64) -> usize {
    (fraction * size as f64) as usize
}

/// A valid symbol with rectangles of it overwritten, cropped at random.
fn damaged_symbol() -> impl Strategy<Value = (Vec<u8>, Image)> {
    (
        valid_symbol(),
        proptest::collection::vec(
            (
                0.0f64..1.0,
                0.0f64..1.0,
                0.0f64..0.5,
                0.0f64..0.5,
                any::<u8>(),
            ),
            0..=6,
        ),
    )
        .prop_map(|((payload, mut image), patches)| {
            for (fx, fy, fw, fh, value) in patches {
                let x0 = part_of(image.width, fx);
                let y0 = part_of(image.height, fy);
                let x1 = (x0 + part_of(image.width, fw)).min(image.width);
                let y1 = (y0 + part_of(image.height, fh)).min(image.height);
                for y in y0..y1 {
                    for x in x0..x1 {
                        image.set(x, y, value);
                    }
                }
            }
            (payload, image)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn noise_never_panics_or_hangs(image in noise_image(), options in options()) {
        decode_within(&image, options, DEADLINE);
    }

    #[test]
    fn blocky_images_never_panic_or_hang(image in blocky_image(), options in options()) {
        decode_within(&image, options, DEADLINE);
    }

    #[test]
    fn stray_finder_patterns_never_panic_or_hang(
        image in fake_finders_image(),
        options in options(),
    ) {
        decode_within(&image, options, DEADLINE);
    }

    #[test]
    fn intact_symbols_always_decode((payload, image) in valid_symbol(), options in options()) {
        let symbols = decode_within(&image, options, DEADLINE);
        prop_assert_eq!(symbols.len(), 1);
        prop_assert_eq!(&symbols[0].bytes, &payload);
    }

    #[test]
    fn damaged_symbols_decode_correctly_or_not_at_all(
        (payload, image) in damaged_symbol(),
        options in options(),
    ) {
        // Error correction either recovers the true payload or gives up; the
        // checksum makes a silently wrong payload a failure.
        for symbol in decode_within(&image, options, DEADLINE) {
            prop_assert_eq!(&symbol.bytes, &payload);
        }
    }
}
