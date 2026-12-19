//! The bindings as JavaScript sees them. Runs in Node: `npm test`.

#![cfg(target_arch = "wasm32")]

use js_sys::{Array, Object, Reflect, Uint8Array};
use qrcode::{Color, EcLevel, QrCode};
use rxing_wasm::{ReadOptions, read_qr_codes_rgba, read_qr_codes_rgba_detailed};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

const TEXT: &[u8] = b"read from JavaScript";

/// RGBA pixels and the side of a square image.
struct Rgba {
    pixels: Vec<u8>,
    side: u32,
}

impl Rgba {
    /// A symbol holding `content`, dark on light.
    fn symbol(content: &[u8]) -> Self {
        Self::symbol_in(content, [0, 0, 0], [255, 255, 255])
    }

    /// A symbol holding `content`, in the given colours.
    fn symbol_in(content: &[u8], dark: [u8; 3], light: [u8; 3]) -> Self {
        const SCALE: usize = 4;
        const QUIET_ZONE: usize = 4;

        let code = QrCode::with_error_correction_level(content, EcLevel::M).expect("a symbol");
        let modules = code.width();
        let colors = code.to_colors();
        let side = (modules + 2 * QUIET_ZONE) * SCALE;
        let mut pixels = Vec::with_capacity(side * side * 4);
        for y in 0..side {
            for x in 0..side {
                let module = (x / SCALE)
                    .checked_sub(QUIET_ZONE)
                    .zip((y / SCALE).checked_sub(QUIET_ZONE))
                    .filter(|&(column, row)| column < modules && row < modules)
                    .map(|(column, row)| colors[row * modules + column]);
                let [red, green, blue] = if module == Some(Color::Dark) {
                    dark
                } else {
                    light
                };
                pixels.extend([red, green, blue, 255]);
            }
        }
        Self {
            pixels,
            side: u32::try_from(side).expect("a small image"),
        }
    }

    /// An image of one colour.
    fn blank(side: u32) -> Self {
        let pixels = usize::try_from(side * side * 4).expect("a small image");
        Self {
            pixels: vec![255; pixels],
            side,
        }
    }

    fn read(&self, options: Option<ReadOptions>) -> Result<Vec<Vec<u8>>, JsValue> {
        let symbols = read_qr_codes_rgba(&self.pixels, self.side, self.side, options)?;
        Ok(symbols
            .iter()
            .map(|bytes| {
                bytes
                    .dyn_into::<Uint8Array>()
                    .expect("a Uint8Array")
                    .to_vec()
            })
            .collect())
    }
}

/// An options object with the given properties.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the read functions take an optional object"
)]
fn options(properties: &[(&str, JsValue)]) -> Option<ReadOptions> {
    let object = Object::new();
    for (key, value) in properties {
        Reflect::set(&object, &JsValue::from_str(key), value).expect("a plain object");
    }
    Some(object.unchecked_into())
}

/// The message of the `Error` that a call threw.
fn message<T: std::fmt::Debug>(result: Result<T, JsValue>) -> String {
    let thrown = result.expect_err("the call throws");
    let error = thrown
        .dyn_into::<js_sys::Error>()
        .expect("what is thrown is an Error");
    String::from(error.message())
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &JsValue::from_str(key)).expect("an object")
}

#[wasm_bindgen_test]
fn reads_a_symbol_without_options() {
    let image = Rgba::symbol(TEXT);
    assert_eq!(image.read(None).expect("no error"), [TEXT]);
    // undefined, null and {} are no options as well
    for none in [JsValue::UNDEFINED, JsValue::NULL, Object::new().into()] {
        let read = image.read(Some(none.unchecked_into()));
        assert_eq!(read.expect("no error"), [TEXT]);
    }
}

#[wasm_bindgen_test]
fn an_image_without_a_symbol_gives_an_empty_array() {
    let blank = Rgba::blank(64);
    let symbols = read_qr_codes_rgba(&blank.pixels, 64, 64, None).expect("no error");
    assert!(Array::is_array(&symbols));
    assert_eq!(symbols.length(), 0);
    let detailed = read_qr_codes_rgba_detailed(&blank.pixels, 64, 64, None).expect("no error");
    assert_eq!(detailed.length(), 0);
    // an image without pixels is one, too
    assert_eq!(
        read_qr_codes_rgba(&[], 0, 0, None)
            .expect("no error")
            .length(),
        0
    );
}

#[wasm_bindgen_test]
fn try_invert_reads_light_symbols_on_dark() {
    const NONE: [&[u8]; 0] = [];
    let inverted = Rgba::symbol_in(TEXT, [255, 255, 255], [0, 0, 0]);
    assert_eq!(inverted.read(None).expect("no error"), NONE);
    let off = options(&[("try_invert", JsValue::FALSE)]);
    assert_eq!(inverted.read(off).expect("no error"), NONE);
    let on = options(&[("try_invert", JsValue::TRUE)]);
    assert_eq!(inverted.read(on).expect("no error"), [TEXT]);
}

#[wasm_bindgen(module = "node:vm")]
extern "C" {
    /// Evaluates `code` in a realm of its own.
    #[wasm_bindgen(js_name = runInNewContext)]
    fn run_in_new_context(code: &str) -> JsValue;
}

#[wasm_bindgen_test]
fn options_need_not_inherit_from_object() {
    let inverted = Rgba::symbol_in(TEXT, [255, 255, 255], [0, 0, 0]);

    let bare: Object = Object::create(JsValue::NULL.unchecked_ref::<Object>());
    let foreign = run_in_new_context("({})");
    for object in [bare.into(), foreign] {
        assert!(!object.is_instance_of::<Object>());
        Reflect::set(&object, &JsValue::from_str("try_invert"), &JsValue::TRUE).expect("an object");
        let read = inverted.read(Some(object.clone().unchecked_into()));
        assert_eq!(read.expect("no error"), [TEXT]);

        Reflect::set(&object, &JsValue::from_str("tryInvert"), &JsValue::TRUE).expect("an object");
        let read = inverted.read(Some(object.unchecked_into()));
        assert_eq!(message(read), "unknown option \"tryInvert\"");
    }

    // an array of another realm is still no options object
    let read = inverted.read(Some(run_in_new_context("[]").unchecked_into()));
    assert_eq!(message(read), "options must be an object");
}

#[wasm_bindgen_test]
fn every_option_is_accepted() {
    let image = Rgba::symbol(TEXT);
    for binarizer in ["hybrid", "global_histogram"] {
        let all = options(&[
            ("try_harder", JsValue::TRUE),
            ("try_invert", JsValue::TRUE),
            ("binarizer", JsValue::from_str(binarizer)),
            ("binarizer_fallback", JsValue::TRUE),
            ("max_symbols", JsValue::from_f64(1.0)),
        ]);
        assert_eq!(image.read(all).expect("no error"), [TEXT], "{binarizer}");
    }
    let undefined = options(&[
        ("try_harder", JsValue::UNDEFINED),
        ("binarizer", JsValue::UNDEFINED),
        ("max_symbols", JsValue::UNDEFINED),
    ]);
    assert_eq!(image.read(undefined).expect("no error"), [TEXT]);
}

#[wasm_bindgen_test]
fn max_symbols_limits_the_result() {
    // two symbols side by side
    let (left, right) = (Rgba::symbol(b"left"), Rgba::symbol(b"right"));
    assert_eq!(left.side, right.side);
    let side = usize::try_from(left.side).expect("a small image");
    let mut pixels = Vec::with_capacity(side * side * 8);
    for row in 0..side {
        let range = row * side * 4..(row + 1) * side * 4;
        pixels.extend_from_slice(&left.pixels[range.clone()]);
        pixels.extend_from_slice(&right.pixels[range]);
    }
    let read = |options| {
        read_qr_codes_rgba(&pixels, left.side * 2, left.side, options)
            .expect("no error")
            .length()
    };

    assert_eq!(read(None), 2);
    assert_eq!(read(options(&[("max_symbols", JsValue::from_f64(1.0))])), 1);
    assert_eq!(read(options(&[("max_symbols", JsValue::from_f64(2.0))])), 2);
    assert_eq!(read(options(&[("max_symbols", JsValue::from_f64(9.0))])), 2);
}

#[wasm_bindgen_test]
fn detailed_symbols_have_the_documented_shape() {
    let image = Rgba::symbol(TEXT);
    let symbols =
        read_qr_codes_rgba_detailed(&image.pixels, image.side, image.side, None).expect("no error");
    assert_eq!(symbols.length(), 1);
    let symbol = symbols.get(0);

    let keys: Vec<String> = Object::keys(symbol.unchecked_ref::<Object>())
        .iter()
        .filter_map(|key| key.as_string())
        .collect();
    assert_eq!(
        keys,
        [
            "version",
            "error_correction_level",
            "mask",
            "modes",
            "ecis",
            "symbology",
            "bytes"
        ]
    );

    assert_eq!(get(&symbol, "version").as_f64(), Some(2.0));
    assert_eq!(
        get(&symbol, "error_correction_level")
            .as_string()
            .as_deref(),
        Some("M")
    );
    let mask = get(&symbol, "mask").as_f64().expect("a number");
    assert!((0.0..8.0).contains(&mask) && mask.fract() == 0.0);
    assert!(get(&symbol, "structured_append").is_undefined());

    let strings = |key: &str| -> Vec<String> {
        Array::from(&get(&symbol, key))
            .iter()
            .map(|value| value.as_string().expect("a string"))
            .collect()
    };
    assert!(Array::is_array(&get(&symbol, "modes")));
    assert_eq!(strings("modes"), ["Byte"]);
    assert!(Array::is_array(&get(&symbol, "ecis")));
    assert_eq!(strings("ecis"), ["unknown"]);

    let symbology = get(&symbol, "symbology");
    assert_eq!(get(&symbology, "code").as_string().as_deref(), Some("Q"));
    assert_eq!(
        get(&symbology, "modifier").as_string().as_deref(),
        Some("1")
    );
    assert_eq!(
        get(&symbology, "ai_flag").as_string().as_deref(),
        Some("None")
    );

    let bytes = get(&symbol, "bytes")
        .dyn_into::<Uint8Array>()
        .expect("a Uint8Array");
    assert_eq!(bytes.to_vec(), TEXT);
}

#[wasm_bindgen_test]
fn a_buffer_of_the_wrong_length_throws() {
    let image = Rgba::symbol(TEXT);
    let short = &image.pixels[..image.pixels.len() - 1];
    for detailed in [false, true] {
        let text = if detailed {
            message(read_qr_codes_rgba_detailed(
                short, image.side, image.side, None,
            ))
        } else {
            message(read_qr_codes_rgba(short, image.side, image.side, None))
        };
        let expected = format!(
            "pixel buffer holds {} bytes, but the dimensions call for {}",
            short.len(),
            image.pixels.len()
        );
        assert_eq!(text, expected);
    }
    // dimensions whose product does not fit
    let text = message(read_qr_codes_rgba(&[], u32::MAX, u32::MAX, None));
    assert!(text.contains("4294967295"), "{text}");
}

#[wasm_bindgen_test]
fn invalid_options_throw() {
    let image = Rgba::symbol(TEXT);
    let throws = |options: Option<ReadOptions>| message(image.read(options));

    assert_eq!(
        throws(options(&[("tryHarder", JsValue::TRUE)])),
        "unknown option \"tryHarder\""
    );
    assert_eq!(
        throws(options(&[("try_harder", JsValue::from_f64(1.0))])),
        "try_harder must be a boolean"
    );
    assert_eq!(
        throws(options(&[("try_invert", JsValue::NULL)])),
        "try_invert must be a boolean"
    );
    assert_eq!(
        throws(options(&[("binarizer_fallback", JsValue::from_str("yes"))])),
        "binarizer_fallback must be a boolean"
    );
    assert_eq!(
        throws(options(&[("binarizer", JsValue::from_str("otsu"))])),
        "binarizer must be \"hybrid\" or \"global_histogram\", not \"otsu\""
    );
    assert_eq!(
        throws(options(&[("binarizer", JsValue::TRUE)])),
        "binarizer must be a string"
    );
    assert_eq!(
        throws(options(&[("max_symbols", JsValue::from_f64(0.0))])),
        "max_symbols must be a positive integer"
    );
    assert_eq!(
        throws(options(&[("max_symbols", JsValue::from_f64(1.5))])),
        "max_symbols must be a positive integer"
    );
    assert_eq!(
        throws(options(&[("max_symbols", JsValue::from_str("1"))])),
        "max_symbols must be a number"
    );

    // what is no plain object is no options object
    for not_an_object in [
        JsValue::TRUE,
        JsValue::from_f64(1.0),
        JsValue::from_str("try_harder"),
        Array::new().into(),
        js_sys::Function::new_no_args("").into(),
    ] {
        assert_eq!(
            throws(Some(not_an_object.unchecked_into())),
            "options must be an object"
        );
    }

    // the detailed function reads its options alike
    let detailed = read_qr_codes_rgba_detailed(
        &image.pixels,
        image.side,
        image.side,
        options(&[("try_harder", JsValue::from_f64(1.0))]),
    );
    assert_eq!(message(detailed), "try_harder must be a boolean");
}
