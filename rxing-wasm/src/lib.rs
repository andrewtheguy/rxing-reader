use rxing_reader::{AIFlag, QrSymbol, decode_qr_codes_luma, rgba_to_luma};
use wasm_bindgen::prelude::*;

/// Render the single-byte ID portion (`code` / `modifier`) of a
/// [`rxing_reader::SymbologyIdentifier`] as a JS string: empty when the byte is zero,
/// otherwise the byte as an ASCII char.
fn ascii_byte_string(b: u8) -> String {
    if b == 0 {
        String::new()
    } else {
        String::from(b as char)
    }
}

fn ai_flag_str(f: AIFlag) -> &'static str {
    match f {
        AIFlag::None => "None",
        AIFlag::GS1 => "GS1",
        AIFlag::Aim => "Aim",
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_DETAILED_QR_SYMBOL: &'static str = r#"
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

/// Run the decode pipeline once with `use_hybrid_binarizer`, then — when
/// `binarizer_fallback` is set and the first pass produced nothing — once
/// more with the opposite binarizer. The two rxing binarizers fail on
/// disjoint inputs (Hybrid loses on stylized clean-bg QRs with colored
/// finders; Global loses on uneven illumination), so retrying the other
/// rescues both failure modes at the cost of an extra full pipeline pass.
/// Default for the wasm export is `binarizer_fallback = false`, matching
/// upstream zxing-wasm which picks a single binarizer per call.
#[allow(clippy::too_many_arguments)] // mirrors the wasm export signature 1:1
fn read_luma(
    luma: Vec<u8>,
    width: usize,
    height: usize,
    try_harder: bool,
    try_invert: bool,
    use_hybrid_binarizer: bool,
    binarizer_fallback: bool,
    max_number_of_symbols: usize,
) -> Result<Vec<QrSymbol>, JsValue> {
    let primary = decode_qr_codes_luma(
        &luma,
        width,
        height,
        try_harder,
        try_invert,
        use_hybrid_binarizer,
        max_number_of_symbols,
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))?;
    if !primary.is_empty() || !binarizer_fallback {
        return Ok(primary);
    }
    decode_qr_codes_luma(
        &luma,
        width,
        height,
        try_harder,
        try_invert,
        !use_hybrid_binarizer,
        max_number_of_symbols,
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Read every QR code in raw RGBA pixels, returning each payload's raw bytes.
///
/// - `rgba`: row-major RGBA pixels, length must equal `width * height * 4`
/// - `try_harder`: spend more time looking for a barcode. Walks a downscale
///   pyramid (factor 3, threshold 500 px) and a 3×3 morphological-close
///   pass per layer, in addition to densifying the finder-pattern scan via
///   rxing's `TryHarder` hint. Equivalent to zxing-wasm's
///   `try_harder + tryDownscale + tryDenoise`.
/// - `try_invert`: retry with the BitMatrix flipped if the first pass yields
///   no results (covers white-on-dark / inverted-reflectance codes).
/// - `use_hybrid_binarizer`: when `true`, use rxing's adaptive
///   `HybridBinarizer`; when `false`, the faster but less robust
///   `GlobalHistogramBinarizer`.
/// - `binarizer_fallback`: when `true` and the primary binarizer produces no
///   results, retry the full pipeline once more with the opposite binarizer.
///   The two binarizers fail on disjoint inputs (Hybrid on stylized clean-bg
///   QRs with colored finders, Global on uneven illumination), so fallback
///   rescues both at the cost of an extra full pipeline pass. Set `false` for
///   battery-critical live scanning, `true` for one-shot image-upload paths.
/// - `max_number_of_symbols`: cap the number of symbols returned per pass.
///   Pass `0` to remove the cap. Pass `1` when only one detection is needed —
///   lets the multi-decode loop short-circuit on the first valid result.
///
/// Retry order when no results: original × invert →
/// (try_harder: original-closed × invert → downscale 1× → 1× closed →
/// downscale 2× → 2× closed → …). The first pass that produces results
/// wins; remaining passes are skipped.
///
/// Rotation is handled natively by rxing's finder-pattern canonical
/// reordering (`generate_finder_pattern_sets` in
/// `rxing-reader/src/qrcode/reader/detector.rs`), so no explicit rotation-retry flag
/// is exposed — empirical testing showed the (now-removed) `try_rotate`
/// loop produced zero additional decodes on every fixture in the test
/// suite. Cameras held sideways / upside-down decode identically to
/// upright captures.
///
/// Returns a JS `Array` of `Uint8Array`, one per detected symbol (empty when
/// none are found). Returns `Err` only for invalid input (e.g. mismatched
/// buffer length). Callers that need a string must decode the bytes
/// themselves (e.g. `new TextDecoder().decode(bytes)`). For per-symbol
/// metadata (version, EC level, mask, modes, etc.) use
/// [`read_qr_codes_rgba_detailed`].
#[wasm_bindgen(unchecked_return_type = "Uint8Array[]")]
#[allow(clippy::too_many_arguments)] // wasm-bindgen call shape; packing into a struct hurts the JS side
pub fn read_qr_codes_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    try_harder: bool,
    try_invert: bool,
    use_hybrid_binarizer: bool,
    binarizer_fallback: bool,
    max_number_of_symbols: u32,
) -> Result<js_sys::Array, JsValue> {
    let width = width as usize;
    let height = height as usize;
    let max_number_of_symbols = max_number_of_symbols as usize;
    let luma = rgba_to_luma(rgba, width, height).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let symbols = read_luma(
        luma,
        width,
        height,
        try_harder,
        try_invert,
        use_hybrid_binarizer,
        binarizer_fallback,
        max_number_of_symbols,
    )?;

    let out = js_sys::Array::new_with_length(symbols.len() as u32);
    for (i, symbol) in symbols.into_iter().enumerate() {
        out.set(
            i as u32,
            js_sys::Uint8Array::from(symbol.bytes.as_slice()).into(),
        );
    }
    Ok(out)
}

/// Read every QR code in raw RGBA pixels, returning a JS `Array` of plain
/// objects — one per detected symbol — carrying both the raw payload and
/// the QR metadata extracted during decoding.
///
/// Each entry has the shape:
/// ```js
/// {
///   version: 4,                       // 1..=40
///   error_correction_level: "M",       // "L"|"M"|"Q"|"H"
///   mask: 3,                          // 0..=7
///   modes: ["Byte"],                  // unique data modes in encounter order
///   structured_append: { index, count, parity } | undefined,
///   ecis: ["UTF8", ...],
///   symbology: { code: "Q", modifier: "1", ai_flag: "None" },
///   bytes: Uint8Array(...)            // raw payload bytes
/// }
/// ```
///
/// `bytes` is a `Uint8Array` view of the raw decoded payload — no UTF-8
/// or base64 conversion happens on the wasm side. JS callers that need
/// text decode it themselves (`new TextDecoder().decode(entry.bytes)`),
/// which lets them pick the encoding and fallback strategy. Other
/// argument semantics match [`read_qr_codes_rgba`].
#[wasm_bindgen(unchecked_return_type = "DetailedQrSymbol[]")]
#[allow(clippy::too_many_arguments)]
pub fn read_qr_codes_rgba_detailed(
    rgba: &[u8],
    width: u32,
    height: u32,
    try_harder: bool,
    try_invert: bool,
    use_hybrid_binarizer: bool,
    binarizer_fallback: bool,
    max_number_of_symbols: u32,
) -> Result<JsValue, JsValue> {
    let width = width as usize;
    let height = height as usize;
    let max_number_of_symbols = max_number_of_symbols as usize;
    let luma = rgba_to_luma(rgba, width, height).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let symbols = read_luma(
        luma,
        width,
        height,
        try_harder,
        try_invert,
        use_hybrid_binarizer,
        binarizer_fallback,
        max_number_of_symbols,
    )?;

    let out = js_sys::Array::new_with_length(symbols.len() as u32);
    for (i, symbol) in symbols.into_iter().enumerate() {
        out.set(i as u32, symbol_to_js_object(symbol)?.into());
    }
    Ok(out.into())
}

/// Build a plain JS object mirroring the fields of a [`QrSymbol`], with
/// `bytes` exposed as a `Uint8Array` rather than re-encoded. Returns the
/// object as a `js_sys::Object` so the caller can either treat it as
/// such or `.into()` it to `JsValue`.
fn symbol_to_js_object(symbol: QrSymbol) -> Result<js_sys::Object, JsValue> {
    let obj = js_sys::Object::new();
    js_sys::Reflect::set(&obj, &"version".into(), &symbol.version.into())?;
    js_sys::Reflect::set(
        &obj,
        &"error_correction_level".into(),
        &symbol.error_correction_level.to_string().into(),
    )?;
    js_sys::Reflect::set(&obj, &"mask".into(), &u32::from(symbol.mask).into())?;

    let modes = js_sys::Array::new();
    for m in &symbol.modes {
        modes.push(&m.to_string().into());
    }
    js_sys::Reflect::set(&obj, &"modes".into(), &modes)?;

    if let Some(sa) = &symbol.structured_append {
        let sa_obj = js_sys::Object::new();
        js_sys::Reflect::set(&sa_obj, &"index".into(), &u32::from(sa.index).into())?;
        js_sys::Reflect::set(&sa_obj, &"count".into(), &u32::from(sa.count).into())?;
        js_sys::Reflect::set(&sa_obj, &"parity".into(), &u32::from(sa.parity).into())?;
        js_sys::Reflect::set(&obj, &"structured_append".into(), &sa_obj)?;
    }

    let ecis = js_sys::Array::new();
    for e in &symbol.ecis {
        ecis.push(&e.to_string().into());
    }
    js_sys::Reflect::set(&obj, &"ecis".into(), &ecis)?;

    let sym = js_sys::Object::new();
    js_sys::Reflect::set(
        &sym,
        &"code".into(),
        &ascii_byte_string(symbol.symbology.code).into(),
    )?;
    js_sys::Reflect::set(
        &sym,
        &"modifier".into(),
        &ascii_byte_string(symbol.symbology.modifier).into(),
    )?;
    js_sys::Reflect::set(
        &sym,
        &"ai_flag".into(),
        &ai_flag_str(symbol.symbology.ai_flag).into(),
    )?;
    js_sys::Reflect::set(&obj, &"symbology".into(), &sym)?;

    js_sys::Reflect::set(
        &obj,
        &"bytes".into(),
        &js_sys::Uint8Array::from(symbol.bytes.as_slice()),
    )?;

    Ok(obj)
}
