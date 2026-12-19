//! JavaScript bindings for [`rxing_reader`]: reading QR codes from RGBA pixels, such as the
//! `ImageData` of a canvas.
//!
//! Both functions take the pixels, the dimensions and an optional options object:
//!
//! ```js
//! const symbols = read_qr_codes_rgba(data, width, height, { try_harder: true });
//! ```
//!
//! | option | type | default | |
//! |---|---|---|---|
//! | `try_harder` | boolean | `false` | Spend more time: scan more densely and, when nothing is found, retry after closing small gaps in the dark areas and at reduced resolutions. |
//! | `try_invert` | boolean | `false` | When nothing is found, retry with black and white swapped, for light symbols on a dark background. |
//! | `binarizer` | `"hybrid"` or `"global_histogram"` | `"hybrid"` | How the image is turned into black and white. The hybrid binarizer follows the local brightness; the global histogram binarizer is faster, and fails on unevenly lit images. |
//! | `binarizer_fallback` | boolean | `false` | When nothing is found, retry everything with the other binarizer. The two fail on different images, so this finds more at up to twice the cost: worth it for a single uploaded image, less so for every frame of a camera. |
//! | `max_symbols` | positive integer | no limit | Stop after this many symbols. |
//!
//! An option that is left out or `undefined` keeps its default. An unknown option, or a value
//! of the wrong type, throws an `Error`, as does a pixel buffer whose length is not
//! `width * height * 4`. An image without a readable symbol is no error: it gives an empty
//! array.
//!
//! Symbols are found at any rotation and when mirrored; neither needs an option.

mod options;

use rxing_reader::{DecodeOptions, LumaImage, QrSymbol, decode};
use wasm_bindgen::prelude::*;

use crate::options::{OptionsError, Value};

#[wasm_bindgen(typescript_custom_section)]
const TYPESCRIPT_TYPES: &'static str = r#"
export interface ReadOptions {
    /** Spend more time looking for symbols. Default: false. */
    try_harder?: boolean;
    /** Retry with black and white swapped when nothing is found. Default: false. */
    try_invert?: boolean;
    /** How the image is turned into black and white. Default: "hybrid". */
    binarizer?: "hybrid" | "global_histogram";
    /** Retry with the other binarizer when nothing is found. Default: false. */
    binarizer_fallback?: boolean;
    /** Stop after this many symbols; a positive integer. Default: no limit. */
    max_symbols?: number;
}

export interface DetailedQrSymbol {
    version: number;
    error_correction_level: "L" | "M" | "Q" | "H";
    mask: number;
    modes: string[];
    structured_append?: { index: number; count: number; parity: number };
    ecis: string[];
    symbology: { code: string; modifier: string; ai_flag: "None" | "GS1" | "Aim" };
    bytes: Uint8Array;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// The options object of the read functions: see the [crate documentation](crate).
    ///
    /// To TypeScript this is the `ReadOptions` interface.
    #[wasm_bindgen(typescript_type = "ReadOptions")]
    #[derive(Debug)]
    pub type ReadOptions;
}

/// Reads every QR code in RGBA pixels and returns the content of each, as bytes.
///
/// `rgba` holds four bytes a pixel, row by row: `width * height * 4` bytes in all, such as
/// the `data` of an `ImageData`. `options` may be left out; `ReadOptions` describes each one.
///
/// The result is an `Array` of `Uint8Array`, one for each symbol in the order they were
/// found, and empty when there is none. Text has to be decoded by the caller, with
/// `new TextDecoder().decode(bytes)` for instance. `read_qr_codes_rgba_detailed` also says
/// how each symbol was encoded.
///
/// # Errors
///
/// Throws an `Error` when `rgba` does not match the dimensions or `options` is not valid.
#[wasm_bindgen(unchecked_return_type = "Uint8Array[]")]
pub fn read_qr_codes_rgba(
    // the `data` of an `ImageData` is a `Uint8ClampedArray`, which TypeScript does not take
    // for the `Uint8Array` that a slice of bytes is declared as
    #[wasm_bindgen(unchecked_param_type = "Uint8Array | Uint8ClampedArray")] rgba: &[u8],
    width: u32,
    height: u32,
    options: Option<ReadOptions>,
) -> Result<js_sys::Array, JsValue> {
    let symbols = read(rgba, width, height, options)?;
    Ok(symbols
        .iter()
        .map(|symbol| js_sys::Uint8Array::from(symbol.bytes.as_slice()))
        .collect())
}

/// Reads every QR code in RGBA pixels and returns the content of each along with how it was
/// encoded.
///
/// The arguments are those of `read_qr_codes_rgba`. The result is an `Array` of objects:
///
/// ```js
/// {
///   version: 4,                    // 1 to 40
///   error_correction_level: "M",   // "L", "M", "Q" or "H"
///   mask: 3,                       // 0 to 7
///   modes: ["Byte"],               // each mode once, in the order of first use
///   structured_append: { index: 0, count: 2, parity: 17 },   // only on symbols of a set
///   ecis: ["26"],                  // ECI assignment numbers, or "unknown"
///   symbology: { code: "Q", modifier: "1", ai_flag: "None" },
///   bytes: Uint8Array(...)         // the content
/// }
/// ```
///
/// # Errors
///
/// Throws an `Error` when `rgba` does not match the dimensions or `options` is not valid.
#[wasm_bindgen(unchecked_return_type = "DetailedQrSymbol[]")]
pub fn read_qr_codes_rgba_detailed(
    #[wasm_bindgen(unchecked_param_type = "Uint8Array | Uint8ClampedArray")] rgba: &[u8],
    width: u32,
    height: u32,
    options: Option<ReadOptions>,
) -> Result<js_sys::Array, JsValue> {
    read(rgba, width, height, options)?
        .iter()
        .map(symbol_to_object)
        .collect()
}

fn read(
    rgba: &[u8],
    width: u32,
    height: u32,
    options: Option<ReadOptions>,
) -> Result<Vec<QrSymbol>, JsValue> {
    let options = decode_options(options)?;
    // a dimension that does not fit is one the buffer cannot match either
    let side = |side: u32| usize::try_from(side).unwrap_or(usize::MAX);
    let image = LumaImage::from_rgba(rgba, side(width), side(height)).map_err(JsError::from)?;
    Ok(decode(&image, &options))
}

/// Reads the options object.
fn decode_options(options: Option<ReadOptions>) -> Result<DecodeOptions, JsValue> {
    let Some(options) = options.map(JsValue::from) else {
        return Ok(DecodeOptions::default());
    };
    if options.is_undefined() || options.is_null() {
        return Ok(DecodeOptions::default());
    }
    // by `typeof`, which leaves out functions, rather than `instanceof Object`, which would
    // also leave out objects without a prototype and those of another realm
    if !options.is_object() || js_sys::Array::is_array(&options) {
        return Err(JsError::from(OptionsError::NotAnObject).into());
    }
    let object: &js_sys::Object = options.unchecked_ref();

    let mut properties = Vec::new();
    for key in js_sys::Object::keys(object) {
        let value = js_sys::Reflect::get(object, &key)?;
        // the keys of an object are strings
        properties.push((key.as_string().unwrap_or_default(), option_value(&value)));
    }
    Ok(options::parse(properties).map_err(JsError::from)?)
}

fn option_value(value: &JsValue) -> Value {
    if value.is_undefined() {
        Value::Undefined
    } else if let Some(boolean) = value.as_bool() {
        Value::Boolean(boolean)
    } else if let Some(number) = value.as_f64() {
        Value::Number(number)
    } else if let Some(string) = value.as_string() {
        Value::String(string)
    } else {
        Value::Other
    }
}

/// Builds the object that describes a symbol to JavaScript.
fn symbol_to_object(symbol: &QrSymbol) -> Result<js_sys::Object, JsValue> {
    let strings = |strings: &mut dyn Iterator<Item = String>| -> js_sys::Array {
        strings.map(JsValue::from).collect()
    };

    let object = js_sys::Object::new();
    set(&object, "version", symbol.version)?;
    set(
        &object,
        "error_correction_level",
        symbol.error_correction_level.to_string(),
    )?;
    set(&object, "mask", symbol.mask)?;
    set(
        &object,
        "modes",
        strings(&mut symbol.modes.iter().map(ToString::to_string)),
    )?;

    if let Some(structured_append) = &symbol.structured_append {
        let part = js_sys::Object::new();
        set(&part, "index", structured_append.index)?;
        set(&part, "count", structured_append.count)?;
        set(&part, "parity", structured_append.parity)?;
        set(&object, "structured_append", part)?;
    }

    set(
        &object,
        "ecis",
        strings(&mut symbol.ecis.iter().map(ToString::to_string)),
    )?;

    let symbology = js_sys::Object::new();
    set(&symbology, "code", symbol.symbology.code.to_string())?;
    set(
        &symbology,
        "modifier",
        symbol.symbology.modifier.to_string(),
    )?;
    set(&symbology, "ai_flag", symbol.symbology.ai_flag.to_string())?;
    set(&object, "symbology", symbology)?;

    set(
        &object,
        "bytes",
        js_sys::Uint8Array::from(symbol.bytes.as_slice()),
    )?;
    Ok(object)
}

fn set(object: &js_sys::Object, key: &str, value: impl Into<JsValue>) -> Result<(), JsValue> {
    js_sys::Reflect::set(object, &JsValue::from_str(key), &value.into()).map(|_| ())
}
