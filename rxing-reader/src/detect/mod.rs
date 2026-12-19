//! Finding QR code symbols in a black-and-white image and reading their modules.
//!
//! Detection starts from the finder patterns: [`find_finder_patterns`] locates them,
//! [`group_finder_patterns`] combines them into the sets that may belong to one symbol, and
//! [`sample_symbol`] works out the grid of modules a set spans and reads it.

mod concentric;
mod cursor;
mod finder;
mod grid;
mod pattern;
mod sampler;

pub(crate) use concentric::FinderPattern;
pub(crate) use finder::{MAX_IMAGE_SIDE, find_finder_patterns, group_finder_patterns};
pub(crate) use grid::sample_symbol;

/// Images for the tests of this module.
#[cfg(test)]
pub(crate) mod test_images {
    use qrcode::{Color, EcLevel, QrCode, Version};

    use crate::bits::BitMatrix;

    /// Paints a square of `size` pixels.
    pub(crate) fn fill(image: &mut BitMatrix, left: usize, top: usize, size: usize, dark: bool) {
        for y in top..top + size {
            for x in left..left + size {
                image.assign(x, y, dark);
            }
        }
    }

    /// Draws a finder pattern with modules of `module` pixels: seven modules wide.
    pub(crate) fn draw_finder_pattern(
        image: &mut BitMatrix,
        left: usize,
        top: usize,
        module: usize,
    ) {
        fill(image, left, top, 7 * module, true);
        fill(image, left + module, top + module, 5 * module, false);
        fill(image, left + 2 * module, top + 2 * module, 3 * module, true);
    }

    /// Draws an alignment pattern with modules of `module` pixels: five modules wide.
    pub(crate) fn draw_alignment_pattern(
        image: &mut BitMatrix,
        left: usize,
        top: usize,
        module: usize,
    ) {
        fill(image, left, top, 5 * module, true);
        fill(image, left + module, top + module, 3 * module, false);
        fill(image, left + 2 * module, top + 2 * module, module, true);
    }

    /// The modules of a symbol of the given version that encodes `data`.
    pub(crate) fn symbol_modules(version: i16, data: &[u8]) -> BitMatrix {
        let code = QrCode::with_version(data, Version::Normal(version), EcLevel::L)
            .expect("data that fits the version");
        let width = code.width();
        let mut modules = BitMatrix::new(width, width);
        for (index, color) in code.to_colors().into_iter().enumerate() {
            modules.assign(index % width, index / width, color == Color::Dark);
        }
        modules
    }

    /// Draws a symbol with `scale` pixels per module and a quiet zone of `quiet` modules.
    pub(crate) fn render_modules(modules: &BitMatrix, scale: usize, quiet: usize) -> BitMatrix {
        let side = (modules.width() + 2 * quiet) * scale;
        let mut image = BitMatrix::new(side, side);
        for y in 0..modules.height() {
            for x in 0..modules.width() {
                if modules.get(x, y) {
                    image.set_region((x + quiet) * scale, (y + quiet) * scale, scale, scale);
                }
            }
        }
        image
    }

    /// The image turned a quarter turn clockwise.
    pub(crate) fn turned(image: &BitMatrix) -> BitMatrix {
        let mut turned = BitMatrix::new(image.height(), image.width());
        for y in 0..image.height() {
            for x in 0..image.width() {
                turned.assign(image.height() - 1 - y, x, image.get(x, y));
            }
        }
        turned
    }

    /// The image mirrored along its main diagonal.
    pub(crate) fn transposed(image: &BitMatrix) -> BitMatrix {
        let mut transposed = BitMatrix::new(image.height(), image.width());
        for y in 0..image.height() {
            for x in 0..image.width() {
                transposed.assign(y, x, image.get(x, y));
            }
        }
        transposed
    }
}
