use super::global_histogram;
use crate::bits::BitMatrix;
use crate::image::LumaImage;

/// Side length, in pixels, of the blocks a threshold is estimated for.
const BLOCK: usize = 8;
/// The number of pixels in a block.
const BLOCK_PIXELS: u32 = 64;
const _: () = assert!(BLOCK * BLOCK == 64);
/// Images smaller than this on either side have too few blocks for local thresholds.
const MIN_DIMENSION: usize = BLOCK * 5;
/// A block whose brightest and darkest pixel differ by no more than this is treated as
/// uniformly light or uniformly dark.
const MIN_DYNAMIC_RANGE: u8 = 24;

/// Splits the image into black and white using a threshold that follows the local
/// brightness, which copes with shadows and gradients that defeat a single global threshold.
///
/// A black point is estimated for every 8×8 block, and each block is then thresholded with
/// the average black point of the 5×5 blocks around it. The method assumes dark modules on a
/// light background at a fine scale; on large uniform areas it produces artefacts.
///
/// Images under 40 pixels on either side fall back to [`global_histogram()`], which is the
/// only case in which `None` is returned.
pub(crate) fn hybrid(image: &LumaImage<'_>) -> Option<BitMatrix> {
    let (width, height) = (image.width(), image.height());
    if width < MIN_DIMENSION || height < MIN_DIMENSION {
        return global_histogram(image);
    }
    let grid = BlockGrid::new(width, height);
    let black_points = block_black_points(image, &grid);

    let mut matrix = BitMatrix::new(width, height);
    for block_y in 0..grid.rows {
        // the 5x5 neighbourhood is shifted inwards at the edges of the grid
        let centre_y = block_y.clamp(2, grid.rows - 3);
        for block_x in 0..grid.columns {
            let centre_x = block_x.clamp(2, grid.columns - 3);
            let sum: u32 = (centre_y - 2..=centre_y + 2)
                .flat_map(|y| &black_points[y * grid.columns..][centre_x - 2..=centre_x + 2])
                .sum();
            let threshold = sum / 25;

            let (left, top) = grid.origin(block_x, block_y);
            for y in top..top + BLOCK {
                for (x, &pixel) in (left..).zip(&image.row(y)[left..left + BLOCK]) {
                    // `<=` rather than `<`, so that pure black stays black under a threshold
                    // of zero
                    if u32::from(pixel) <= threshold {
                        matrix.set(x, y);
                    }
                }
            }
        }
    }
    Some(matrix)
}

/// The division of an image into blocks. When a dimension is not a multiple of the block
/// size, the last block is moved back to end at the image edge and overlaps its neighbour.
struct BlockGrid {
    columns: usize,
    rows: usize,
    max_left: usize,
    max_top: usize,
}

impl BlockGrid {
    fn new(width: usize, height: usize) -> Self {
        Self {
            columns: width.div_ceil(BLOCK),
            rows: height.div_ceil(BLOCK),
            max_left: width - BLOCK,
            max_top: height - BLOCK,
        }
    }

    /// The top-left pixel of a block.
    fn origin(&self, block_x: usize, block_y: usize) -> (usize, usize) {
        (
            (block_x * BLOCK).min(self.max_left),
            (block_y * BLOCK).min(self.max_top),
        )
    }
}

/// Estimates, for every block, the brightness at or below which its pixels are black.
fn block_black_points(image: &LumaImage<'_>, grid: &BlockGrid) -> Vec<u32> {
    let mut black_points = vec![0; grid.columns * grid.rows];
    for block_y in 0..grid.rows {
        for block_x in 0..grid.columns {
            let (left, top) = grid.origin(block_x, block_y);
            let pixels = (top..top + BLOCK).flat_map(|y| &image.row(y)[left..left + BLOCK]);
            let (mut sum, mut min, mut max) = (0_u32, u8::MAX, u8::MIN);
            for &pixel in pixels {
                sum += u32::from(pixel);
                min = min.min(pixel);
                max = max.max(pixel);
            }

            let index = block_y * grid.columns + block_x;
            black_points[index] = if max - min > MIN_DYNAMIC_RANGE {
                // a block with contrast: the mean separates its dark pixels from its light ones
                sum / BLOCK_PIXELS
            } else {
                // A block without contrast is all light or all dark, and splitting it at its
                // mean would turn noise into data. Assume background, with a black point well
                // below it ...
                let background = u32::from(min) / 2;
                if block_x > 0 && block_y > 0 {
                    // ... unless it is darker than what the blocks above and to the left
                    // settled on. Symbols are surrounded by light background, where the
                    // estimates are sound, and this carries them into a symbol's dark
                    // interior.
                    let neighbours = (black_points[index - grid.columns]
                        + 2 * black_points[index - 1]
                        + black_points[index - grid.columns - 1])
                        / 4;
                    if u32::from(min) < neighbours {
                        neighbours
                    } else {
                        background
                    }
                } else {
                    background
                }
            };
        }
    }
    black_points
}

#[cfg(test)]
mod tests {
    use super::{global_histogram, hybrid};
    use crate::bits::BitMatrix;
    use crate::image::LumaImage;

    fn image_from(
        width: usize,
        height: usize,
        pixel: impl Fn(usize, usize) -> u8,
    ) -> LumaImage<'static> {
        let data = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| pixel(x, y))
            .collect::<Vec<_>>();
        LumaImage::new(data, width, height).unwrap()
    }

    /// 4-pixel squares alternating between dark and light.
    fn is_dark_square(x: usize, y: usize) -> bool {
        (x / 4 + y / 4).is_multiple_of(2)
    }

    #[test]
    fn checkerboard_is_reproduced() {
        let image = image_from(64, 48, |x, y| if is_dark_square(x, y) { 20 } else { 230 });
        let matrix = hybrid(&image).unwrap();
        for y in 0..48 {
            for x in 0..64 {
                assert_eq!(matrix.get(x, y), is_dark_square(x, y), "({x}, {y})");
            }
        }
    }

    #[test]
    fn threshold_follows_a_brightness_gradient() {
        // the lit side's "black" (150) is brighter than the shaded side's "white" (120), so
        // no single threshold can be right for both
        let image = image_from(160, 48, |x, y| {
            let dark = is_dark_square(x, y);
            match (x < 80, dark) {
                (true, true) => 30,
                (true, false) => 120,
                (false, true) => 150,
                (false, false) => 250,
            }
        });

        let global = global_histogram(&image).unwrap();
        let global_errors = (0..160)
            .filter(|&x| global.get(x, 20) != is_dark_square(x, 20))
            .count();
        assert!(
            global_errors > 30,
            "global threshold made {global_errors} errors"
        );

        let matrix = hybrid(&image).unwrap();
        for y in 0..48 {
            // skip the blocks next to the brightness step, whose neighbourhoods straddle it
            for x in (0..160).filter(|x| !(56..104).contains(x)) {
                assert_eq!(matrix.get(x, y), is_dark_square(x, y), "({x}, {y})");
            }
        }
    }

    #[test]
    fn uniform_images_are_white_unless_pure_black() {
        for level in [1, 90, 255] {
            let matrix = hybrid(&image_from(48, 48, |_, _| level)).unwrap();
            assert_eq!(matrix, BitMatrix::new(48, 48), "level {level}");
        }
        let mut all_set = BitMatrix::new(48, 48);
        all_set.invert();
        assert_eq!(hybrid(&image_from(48, 48, |_, _| 0)).unwrap(), all_set);
    }

    #[test]
    fn large_dark_area_stays_dark_inside() {
        // a 40x40 dark square: its inner blocks have no contrast of their own and take their
        // black point from the blocks towards the top-left
        let inside = |x: usize, y: usize| (16..56).contains(&x) && (16..56).contains(&y);
        let image = image_from(72, 72, |x, y| if inside(x, y) { 25 } else { 235 });
        let matrix = hybrid(&image).unwrap();
        for y in 0..72 {
            for x in 0..72 {
                assert_eq!(matrix.get(x, y), inside(x, y), "({x}, {y})");
            }
        }
    }

    #[test]
    fn dimensions_need_not_be_multiples_of_the_block_size() {
        for (width, height) in [(41, 40), (40, 47), (45, 43), (63, 65)] {
            let image = image_from(
                width,
                height,
                |x, y| {
                    if is_dark_square(x, y) { 20 } else { 230 }
                },
            );
            let matrix = hybrid(&image).unwrap();
            assert_eq!((matrix.width(), matrix.height()), (width, height));
            for y in 0..height {
                for x in 0..width {
                    assert_eq!(
                        matrix.get(x, y),
                        is_dark_square(x, y),
                        "({x}, {y}) of {width}x{height}"
                    );
                }
            }
        }
    }

    #[test]
    fn small_images_use_the_global_threshold() {
        for (width, height) in [(39, 100), (100, 39), (10, 10)] {
            let image = image_from(width, height, |x, _| if x % 6 < 3 { 40 } else { 200 });
            assert_eq!(hybrid(&image), global_histogram(&image), "{width}x{height}");
            assert!(hybrid(&image).is_some());
        }
        // ... including its failure on images without contrast
        assert_eq!(hybrid(&image_from(20, 20, |_, _| 0)), None);
        assert_eq!(hybrid(&LumaImage::new(Vec::new(), 0, 0).unwrap()), None);
    }
}
