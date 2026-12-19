//! Helpers shared by the integration tests.
//!
//! Every test binary goes through [`decode`] rather than calling the library
//! directly, so the suites describe behaviour and stay valid when the public
//! API changes shape.

// Each test binary compiles this module separately and uses a different
// subset of it.
#![allow(dead_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use image::ImageReader;
use std::num::NonZeroUsize;

use rxing_reader::{Binarizer, DecodeOptions, LumaImage, QrSymbol};

/// Decode settings, mirroring the knobs the library exposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Options {
    pub try_harder: bool,
    pub try_invert: bool,
    pub hybrid: bool,
    /// `None` returns every symbol found.
    pub max_symbols: Option<usize>,
}

impl Options {
    /// Hybrid binarizer, no retries, every symbol.
    pub(crate) const DEFAULT: Self = Self {
        try_harder: false,
        try_invert: false,
        hybrid: true,
        max_symbols: None,
    };

    /// Everything switched on: the most permissive single pass.
    pub(crate) const THOROUGH: Self = Self {
        try_harder: true,
        try_invert: true,
        hybrid: true,
        max_symbols: None,
    };

    /// All eight `(try_harder, try_invert, hybrid)` combinations.
    pub(crate) fn all_combinations() -> impl Iterator<Item = Self> {
        (0..8u8).map(|bits| Self {
            try_harder: bits & 0b100 != 0,
            try_invert: bits & 0b010 != 0,
            hybrid: bits & 0b001 != 0,
            max_symbols: None,
        })
    }

    /// Short label such as `hard+invert+hybrid` for assertion messages.
    pub(crate) fn label(self) -> String {
        let mut parts = Vec::new();
        if self.try_harder {
            parts.push("hard");
        }
        if self.try_invert {
            parts.push("invert");
        }
        parts.push(if self.hybrid { "hybrid" } else { "global" });
        parts.join("+")
    }
}

/// An 8-bit greyscale image, row-major.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Image {
    pub luma: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

impl Image {
    pub(crate) fn new(luma: Vec<u8>, width: usize, height: usize) -> Self {
        assert_eq!(luma.len(), width * height, "luma length must match size");
        Self {
            luma,
            width,
            height,
        }
    }

    /// A uniformly `value`-coloured image.
    pub(crate) fn filled(width: usize, height: usize, value: u8) -> Self {
        Self::new(vec![value; width * height], width, height)
    }

    /// Loads an image file from `tests/fixtures/`.
    pub(crate) fn fixture(name: &str) -> Self {
        Self::load(&fixtures_dir().join(name))
    }

    pub(crate) fn load(path: &Path) -> Self {
        let rgba = ImageReader::open(path)
            .unwrap_or_else(|e| panic!("open {}: {e}", path.display()))
            .with_guessed_format()
            .unwrap_or_else(|e| panic!("guess format of {}: {e}", path.display()))
            .decode()
            .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()))
            .into_rgba8();
        let (width, height) = (rgba.width() as usize, rgba.height() as usize);
        let luma = LumaImage::from_rgba(rgba.as_raw(), width, height).expect("rgba to luma");
        Self::new(luma.data().to_vec(), width, height)
    }

    /// Renders a square module grid (`true` = dark) at `scale` pixels per
    /// module with a light border of `quiet_zone` modules.
    pub(crate) fn from_modules(
        modules: &[bool],
        side: usize,
        scale: usize,
        quiet_zone: usize,
    ) -> Self {
        assert_eq!(modules.len(), side * side, "module grid must be square");
        let size = (side + 2 * quiet_zone) * scale;
        let mut image = Self::filled(size, size, 255);
        for (index, _) in modules.iter().enumerate().filter(|&(_, &dark)| dark) {
            let (mx, my) = (index % side, index / side);
            let (x0, y0) = ((mx + quiet_zone) * scale, (my + quiet_zone) * scale);
            for y in y0..y0 + scale {
                image.luma[y * size + x0..y * size + x0 + scale].fill(0);
            }
        }
        image
    }

    /// Renders a `cols` x `rows` grid of cells (`true` = dark), each `cell`
    /// pixels square, with no border.
    pub(crate) fn from_modules_rect(cells: &[bool], cols: usize, rows: usize, cell: usize) -> Self {
        assert_eq!(cells.len(), cols * rows, "cell grid must match its size");
        let (width, height) = (cols * cell, rows * cell);
        let mut luma = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                luma.push(if cells[(y / cell) * cols + x / cell] {
                    0
                } else {
                    255
                });
            }
        }
        Self::new(luma, width, height)
    }

    pub(crate) fn get(&self, x: usize, y: usize) -> u8 {
        self.luma[y * self.width + x]
    }

    pub(crate) fn set(&mut self, x: usize, y: usize, value: u8) {
        self.luma[y * self.width + x] = value;
    }

    /// Rotates the image 90° clockwise.
    pub(crate) fn rotated_cw(&self) -> Self {
        let (width, height) = (self.height, self.width);
        let mut luma = Vec::with_capacity(self.luma.len());
        for y in 0..height {
            for x in 0..width {
                luma.push(self.get(y, self.height - 1 - x));
            }
        }
        Self::new(luma, width, height)
    }

    /// Flips the image left to right.
    pub(crate) fn mirrored(&self) -> Self {
        let luma = self
            .luma
            .chunks_exact(self.width)
            .flat_map(|row| row.iter().rev().copied())
            .collect();
        Self::new(luma, self.width, self.height)
    }

    /// Swaps light and dark.
    pub(crate) fn inverted(&self) -> Self {
        let luma = self.luma.iter().map(|&v| 255 - v).collect();
        Self::new(luma, self.width, self.height)
    }

    /// Copies `other` into this image with its top-left corner at `(x, y)`.
    pub(crate) fn paste(&mut self, other: &Self, x: usize, y: usize) {
        for row in 0..other.height {
            let dst = (y + row) * self.width + x;
            let src = row * other.width;
            self.luma[dst..dst + other.width].copy_from_slice(&other.luma[src..src + other.width]);
        }
    }
}

pub(crate) fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Decodes every QR symbol in `image`.
pub(crate) fn decode(image: &Image, options: Options) -> Vec<QrSymbol> {
    let luma =
        LumaImage::new(&image.luma, image.width, image.height).expect("one byte for every pixel");
    let options = DecodeOptions::default()
        .try_harder(options.try_harder)
        .try_invert(options.try_invert)
        .binarizer(if options.hybrid {
            Binarizer::Hybrid
        } else {
            Binarizer::GlobalHistogram
        })
        .max_symbols(options.max_symbols.and_then(NonZeroUsize::new));
    rxing_reader::decode(&luma, &options)
}

/// Decodes on a worker thread and fails the test if it does not finish within
/// `limit`, so a non-terminating decode shows up as a failure, not a hang.
pub(crate) fn decode_within(image: &Image, options: Options, limit: Duration) -> Vec<QrSymbol> {
    let (sender, receiver) = mpsc::channel();
    let worker_image = image.clone();
    let worker = thread::spawn(move || {
        // The receiver is gone only if the deadline already fired.
        let _ = sender.send(decode(&worker_image, options));
    });
    match receiver.recv_timeout(limit) {
        Ok(symbols) => {
            worker.join().expect("decode worker");
            symbols
        }
        Err(mpsc::RecvTimeoutError::Timeout) => panic!(
            "decode of a {}x{} image with {} did not finish within {limit:?}",
            image.width,
            image.height,
            options.label()
        ),
        Err(mpsc::RecvTimeoutError::Disconnected) => match worker.join() {
            Err(panic) => std::panic::resume_unwind(panic),
            Ok(()) => unreachable!("worker exited without sending a result"),
        },
    }
}

/// One-line, stable description of a symbol: metadata then payload in hex.
pub(crate) fn describe(symbol: &QrSymbol) -> String {
    let mut out = format!(
        "v{} ec={} mask={} modes=",
        symbol.version, symbol.error_correction_level, symbol.mask
    );
    push_joined(&mut out, &symbol.modes);
    out.push_str(" ecis=");
    push_joined(&mut out, &symbol.ecis);
    match symbol.structured_append {
        Some(sa) => write!(out, " sa={}/{}/{}", sa.index, sa.count, sa.parity),
        None => write!(out, " sa=-"),
    }
    .expect("write to string");
    write!(
        out,
        " id={} ai={} bytes=",
        symbol.symbology, symbol.symbology.ai_flag
    )
    .expect("write to string");
    for byte in &symbol.bytes {
        write!(out, "{byte:02x}").expect("write to string");
    }
    out
}

fn push_joined<T: std::fmt::Display>(out: &mut String, items: &[T]) {
    if items.is_empty() {
        out.push('-');
    }
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write!(out, "{item}").expect("write to string");
    }
}
