//! Reading the modules of a symbol out of an image.

use std::ops::Range;

use crate::{
    bits::BitMatrix,
    geometry::{PerspectiveTransform, Point},
};

/// A rectangle of modules together with the mapping from module coordinates to the pixels of
/// the image, which describes how that part of the symbol lies in the image.
#[derive(Debug, Clone)]
pub(crate) struct Region {
    pub(crate) columns: Range<usize>,
    pub(crate) rows: Range<usize>,
    pub(crate) to_image: PerspectiveTransform,
}

impl Region {
    /// The pixel that the centre of a module falls on, if it is inside the image.
    fn pixel(&self, image: &BitMatrix, column: usize, row: usize) -> Option<Point> {
        self.to_image
            .apply(Point::pixel_center(column, row))
            .filter(|&pixel| image.contains(pixel))
    }
}

/// Samples a square symbol with `dimension` modules along each side: every module in one of
/// the `regions` is set if the image is dark at its centre.
///
/// Returns `None` if a module of a region falls outside the image, or if a region is empty or
/// reaches beyond the symbol.
pub(crate) fn sample_grid(
    image: &BitMatrix,
    dimension: usize,
    regions: &[Region],
) -> Option<BitMatrix> {
    if dimension == 0 {
        return None;
    }

    // most regions that do not fit have a corner outside the image; find those first
    for region in regions {
        if region.columns.end > dimension || region.rows.end > dimension {
            return None;
        }
        let last_column = region.columns.end.checked_sub(1)?;
        let last_row = region.rows.end.checked_sub(1)?;
        for (column, row) in [
            (region.columns.start, region.rows.start),
            (last_column, region.rows.start),
            (last_column, last_row),
            (region.columns.start, last_row),
        ] {
            region.pixel(image, column, row)?;
        }
    }

    let mut modules = BitMatrix::new(dimension, dimension);
    for region in regions {
        for row in region.rows.clone() {
            for column in region.columns.clone() {
                if image.at(region.pixel(image, column, row)?) {
                    modules.set(column, row);
                }
            }
        }
    }
    Some(modules)
}

#[cfg(test)]
mod tests {
    use super::{Region, sample_grid};
    use crate::{
        bits::BitMatrix,
        geometry::{PerspectiveTransform, Point, Quadrilateral},
    };

    /// Maps the modules of a symbol of `dimension` modules onto the given corners in the
    /// image, clockwise from the top left.
    fn onto(dimension: usize, corners: [(f32, f32); 4]) -> PerspectiveTransform {
        let side = dimension as f32;
        let modules = Quadrilateral::rectangle(0.0, 0.0, side, side);
        let pixels = Quadrilateral(corners.map(|(x, y)| Point::new(x, y)));
        PerspectiveTransform::between(&modules, &pixels).expect("a convex quadrilateral")
    }

    fn whole(dimension: usize, to_image: PerspectiveTransform) -> Region {
        Region {
            columns: 0..dimension,
            rows: 0..dimension,
            to_image,
        }
    }

    const SYMBOL: [&str; 4] = ["#..#", ".#..", "##.#", "...#"];

    /// The symbol drawn with modules of `module` pixels at an offset in a larger image.
    fn drawn(module: usize, left: usize, top: usize) -> BitMatrix {
        let mut image = BitMatrix::new(left + 4 * module + 3, top + 4 * module + 5);
        for (row, line) in SYMBOL.iter().enumerate() {
            for (column, pixel) in line.chars().enumerate() {
                if pixel == '#' {
                    image.set_region(left + column * module, top + row * module, module, module);
                }
            }
        }
        image
    }

    #[test]
    fn samples_an_upright_symbol() {
        for module in [1, 2, 5] {
            let image = drawn(module, 7, 3);
            let (left, top, size) = (7.0, 3.0, 4.0 * module as f32);
            let to_image = onto(
                4,
                [
                    (left, top),
                    (left + size, top),
                    (left + size, top + size),
                    (left, top + size),
                ],
            );
            let sampled = sample_grid(&image, 4, &[whole(4, to_image)]).expect("inside");
            assert_eq!(sampled.render(), SYMBOL, "module {module}");
        }
    }

    #[test]
    fn samples_a_rotated_symbol() {
        // the corners given a quarter turn on: the symbol's top left is at the top right of
        // the drawing, so the sampled modules are the drawing turned back
        let image = drawn(3, 0, 0);
        let to_image = onto(4, [(12.0, 0.0), (12.0, 12.0), (0.0, 12.0), (0.0, 0.0)]);
        let sampled = sample_grid(&image, 4, &[whole(4, to_image)]).expect("inside");
        assert_eq!(sampled.render(), ["#.##", "....", ".##.", "#.#."]);
    }

    #[test]
    fn regions_are_sampled_with_their_own_mapping() {
        let image = drawn(2, 0, 0);
        let exact = onto(4, [(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)]);
        // shifted one module to the right
        let shifted = onto(4, [(2.0, 0.0), (10.0, 0.0), (10.0, 8.0), (2.0, 8.0)]);
        let regions = [
            Region {
                columns: 0..4,
                rows: 0..2,
                to_image: exact,
            },
            Region {
                columns: 0..3,
                rows: 2..4,
                to_image: shifted,
            },
        ];
        let sampled = sample_grid(&image, 4, &regions).expect("inside");
        // the lower half reads the drawing from its second column on; the module no region
        // covers stays clear
        assert_eq!(sampled.render(), ["#..#", ".#..", "#.#.", "..#."]);
    }

    #[test]
    fn symbol_reaching_outside_the_image_is_not_sampled() {
        let image = drawn(2, 0, 0);
        for corners in [
            [(-2.0, 0.0), (6.0, 0.0), (6.0, 8.0), (-2.0, 8.0)],
            [(0.0, -2.0), (8.0, -2.0), (8.0, 6.0), (0.0, 6.0)],
            [(4.0, 0.0), (12.5, 0.0), (12.5, 8.0), (4.0, 8.0)],
            [(0.0, 6.0), (8.0, 6.0), (8.0, 14.5), (0.0, 14.5)],
        ] {
            let region = whole(4, onto(4, corners));
            assert_eq!(sample_grid(&image, 4, &[region]), None, "{corners:?}");
        }
    }

    #[test]
    fn malformed_regions_are_rejected() {
        let image = drawn(2, 0, 0);
        let to_image = onto(4, [(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)]);
        let region = |columns, rows| Region {
            columns,
            rows,
            to_image,
        };
        assert_eq!(sample_grid(&image, 0, &[]), None);
        assert_eq!(sample_grid(&image, 4, &[region(0..5, 0..4)]), None);
        assert_eq!(sample_grid(&image, 4, &[region(0..4, 2..5)]), None);
        assert_eq!(sample_grid(&image, 4, &[region(0..0, 0..4)]), None);
        assert_eq!(sample_grid(&image, 4, &[region(0..4, 0..0)]), None);
        // no regions: nothing is sampled
        let empty = sample_grid(&image, 4, &[]).expect("an empty symbol");
        assert_eq!(empty.render(), ["....", "....", "....", "...."]);
    }
}
