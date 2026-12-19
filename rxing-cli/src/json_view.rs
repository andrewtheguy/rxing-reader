//! Serde-serializable view of a [`QrSymbol`] for emission to JSON.
//!
//! Used by `rxing-cli` to write a JSON array to stdout. The wasm crate
//! does not depend on this module — it returns native JS objects with
//! `bytes: Uint8Array` directly, so text/base64 encoding is a
//! CLI-only concern.
//!
//! Payload representation is controlled per call via the `binary` toggle
//! passed to [`symbol_to_view`]; the choice is uniform across every
//! symbol in the call, so consumers know up front which field to read.
//!
//! - `binary = false` → flattened `text: String`. Valid UTF-8 payloads
//!   decode directly; for invalid UTF-8, each byte is mapped to its
//!   Latin-1 code point (byte = `char`), keeping the round-trip
//!   lossless. The JSON output escapes non-ASCII as `\uXXXX`, so the
//!   wire bytes are pure ASCII regardless of payload content.
//! - `binary = true` → flattened `bytes_b64: String` carrying base64
//!   (STANDARD alphabet) of the raw payload bytes.
//!
//! The on-wire shape (with `binary = false`) is:
//! ```json
//! {
//!   "version": 4,
//!   "error_correction_level": "M",
//!   "mask": 3,
//!   "modes": ["Byte"],
//!   "structured_append": { "index": 0, "count": 2, "parity": 17 },
//!   "ecis": ["26"],
//!   "symbology": { "code": "Q", "modifier": "1", "ai_flag": "None" },
//!   "text": "hello"
//! }
//! ```

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use rxing_reader::{QrSymbol, StructuredAppend, SymbologyIdentifier};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct SymbolView {
    pub version: u8,
    pub error_correction_level: String,
    pub mask: u8,
    pub modes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured_append: Option<StructuredAppendView>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ecis: Vec<String>,
    pub symbology: SymbologyView,
    #[serde(flatten)]
    pub payload: PayloadView,
}

#[derive(Serialize)]
pub(crate) struct StructuredAppendView {
    pub index: u8,
    pub count: u8,
    pub parity: u8,
}

#[derive(Serialize)]
pub(crate) struct SymbologyView {
    pub code: String,
    pub modifier: String,
    pub ai_flag: String,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum PayloadView {
    Text { text: String },
    BytesB64 { bytes_b64: String },
}

/// The content of a symbol as text: as it is when it is valid UTF-8, and otherwise with
/// every byte taken for the Latin-1 character of that number, which loses nothing.
pub(crate) fn bytes_to_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().copied().map(char::from).collect(),
    }
}

pub(crate) fn symbol_to_view(symbol: &QrSymbol, binary: bool) -> SymbolView {
    let payload = if binary {
        PayloadView::BytesB64 {
            bytes_b64: BASE64.encode(&symbol.bytes),
        }
    } else {
        PayloadView::Text {
            text: bytes_to_text(&symbol.bytes),
        }
    };
    SymbolView {
        version: symbol.version,
        error_correction_level: symbol.error_correction_level.to_string(),
        mask: symbol.mask,
        modes: symbol.modes.iter().map(ToString::to_string).collect(),
        structured_append: symbol.structured_append.map(sa_view),
        ecis: symbol.ecis.iter().map(ToString::to_string).collect(),
        symbology: symbology_view(&symbol.symbology),
        payload,
    }
}

pub(crate) fn sa_view(info: StructuredAppend) -> StructuredAppendView {
    StructuredAppendView {
        index: info.index,
        count: info.count,
        parity: info.parity,
    }
}

pub(crate) fn symbology_view(sym: &SymbologyIdentifier) -> SymbologyView {
    SymbologyView {
        code: sym.code.to_string(),
        modifier: sym.modifier.to_string(),
        ai_flag: sym.ai_flag.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rxing_reader::{AiFlag, ErrorCorrectionLevel};

    fn symbol_with_bytes(bytes: Vec<u8>) -> QrSymbol {
        QrSymbol {
            bytes,
            version: 1,
            error_correction_level: ErrorCorrectionLevel::M,
            mask: 0,
            modes: Vec::new(),
            structured_append: None,
            ecis: Vec::new(),
            symbology: SymbologyIdentifier {
                code: 'Q',
                modifier: '1',
                ai_flag: AiFlag::None,
            },
        }
    }

    #[test]
    fn text_mode_ascii_payload() {
        let view = symbol_to_view(&symbol_with_bytes(b"hello".to_vec()), false);
        match view.payload {
            PayloadView::Text { text } => assert_eq!(text, "hello"),
            PayloadView::BytesB64 { .. } => panic!("expected text variant"),
        }
    }

    #[test]
    fn text_mode_valid_utf8_payload() {
        let view = symbol_to_view(&symbol_with_bytes("héllo".as_bytes().to_vec()), false);
        match view.payload {
            PayloadView::Text { text } => assert_eq!(text, "héllo"),
            PayloadView::BytesB64 { .. } => panic!("expected text variant"),
        }
    }

    #[test]
    fn text_mode_invalid_utf8_maps_byte_to_latin1_char() {
        let raw = vec![0xFFu8, 0xFE, 0x00, b'A'];
        let view = symbol_to_view(&symbol_with_bytes(raw.clone()), false);
        let text = match view.payload {
            PayloadView::Text { text } => text,
            PayloadView::BytesB64 { .. } => panic!("expected text variant"),
        };
        let chars: Vec<u32> = text.chars().map(|c| c as u32).collect();
        let expected: Vec<u32> = raw.iter().map(|&b| u32::from(b)).collect();
        assert_eq!(chars, expected);
    }

    #[test]
    fn binary_mode_emits_base64_for_ascii_payload() {
        let view = symbol_to_view(&symbol_with_bytes(b"hello".to_vec()), true);
        match view.payload {
            PayloadView::BytesB64 { bytes_b64 } => assert_eq!(bytes_b64, "aGVsbG8="),
            PayloadView::Text { .. } => panic!("expected bytes_b64 variant"),
        }
    }

    #[test]
    fn binary_mode_emits_base64_for_invalid_utf8() {
        let raw = vec![0xFFu8, 0xFE, 0x00, b'A'];
        let view = symbol_to_view(&symbol_with_bytes(raw.clone()), true);
        match view.payload {
            PayloadView::BytesB64 { bytes_b64 } => {
                assert_eq!(bytes_b64, BASE64.encode(&raw));
            }
            PayloadView::Text { .. } => panic!("expected bytes_b64 variant"),
        }
    }
}
