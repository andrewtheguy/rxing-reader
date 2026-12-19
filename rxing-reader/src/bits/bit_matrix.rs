use crate::geometry::Point;

const WORD_BITS: usize = u64::BITS as usize;

/// A rectangular grid of bits, used both for binarized images (a set bit is a dark pixel) and
/// for sampled symbols (a set bit is a dark module).
///
/// `x` is the column, counted from the left, and `y` the row, counted from the top. Rows are
/// packed into 64-bit words, least significant bit first, and each row starts on a new word.
/// The unused high bits of a row's last word are always zero, which keeps the derived
/// equality meaningful.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BitMatrix {
    width: usize,
    height: usize,
    words_per_row: usize,
    words: Vec<u64>,
}

impl BitMatrix {
    /// A matrix with every bit clear.
    ///
    /// # Panics
    ///
    /// Panics if the storage size overflows `usize`.
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let words_per_row = width.div_ceil(WORD_BITS);
        let len = words_per_row
            .checked_mul(height)
            .expect("bit matrix size overflows usize");
        Self {
            width,
            height,
            words_per_row,
            words: vec![0; len],
        }
    }

    pub(crate) const fn width(&self) -> usize {
        self.width
    }

    pub(crate) const fn height(&self) -> usize {
        self.height
    }

    /// The bit at column `x` of row `y`, or `None` outside the matrix.
    pub(crate) fn try_get(&self, x: usize, y: usize) -> Option<bool> {
        (x < self.width && y < self.height).then(|| {
            let word = self.words[y * self.words_per_row + x / WORD_BITS];
            (word >> (x % WORD_BITS)) & 1 != 0
        })
    }

    /// The bit at column `x` of row `y`; everything outside the matrix reads as clear.
    pub(crate) fn get(&self, x: usize, y: usize) -> bool {
        self.try_get(x, y).unwrap_or(false)
    }

    /// Whether `point` lies inside the matrix.
    pub(crate) fn contains(&self, point: Point) -> bool {
        // `as f32` rounds dimensions above 2^24, far beyond any image this crate can hold
        0.0 <= point.x
            && point.x < self.width as f32
            && 0.0 <= point.y
            && point.y < self.height as f32
    }

    /// The bit of the pixel containing `point`; everything outside the matrix reads as clear.
    pub(crate) fn at(&self, point: Point) -> bool {
        // the casts truncate towards zero, which is the pixel index for a point inside
        self.contains(point) && self.get(point.x as usize, point.y as usize)
    }

    /// Sets the bit at column `x` of row `y`.
    ///
    /// # Panics
    ///
    /// Panics if the position is outside the matrix.
    pub(crate) fn set(&mut self, x: usize, y: usize) {
        self.assign(x, y, true);
    }

    /// Sets or clears the bit at column `x` of row `y`.
    ///
    /// # Panics
    ///
    /// Panics if the position is outside the matrix.
    pub(crate) fn assign(&mut self, x: usize, y: usize, value: bool) {
        assert!(
            x < self.width && y < self.height,
            "({x}, {y}) is outside a {}x{} bit matrix",
            self.width,
            self.height
        );
        let word = &mut self.words[y * self.words_per_row + x / WORD_BITS];
        let mask = 1 << (x % WORD_BITS);
        if value {
            *word |= mask;
        } else {
            *word &= !mask;
        }
    }

    /// Sets every bit in the `width` × `height` block whose top-left corner is `(left, top)`.
    ///
    /// # Panics
    ///
    /// Panics if the block does not fit inside the matrix.
    pub(crate) fn set_region(&mut self, left: usize, top: usize, width: usize, height: usize) {
        for y in top..top + height {
            for x in left..left + width {
                self.set(x, y);
            }
        }
    }

    /// Flips every bit.
    pub(crate) fn invert(&mut self) {
        if self.words_per_row == 0 {
            return;
        }
        let used_in_last_word = self.width - (self.words_per_row - 1) * WORD_BITS;
        let last_word_mask = u64::MAX >> (WORD_BITS - used_in_last_word);
        for row in self.words.chunks_exact_mut(self.words_per_row) {
            for word in row.iter_mut() {
                *word = !*word;
            }
            row[self.words_per_row - 1] &= last_word_mask;
        }
    }

    /// The bits of row `y`, from left to right.
    ///
    /// # Panics
    ///
    /// Panics if `y` is not below the height.
    pub(crate) fn row(&self, y: usize) -> impl Iterator<Item = bool> + '_ {
        assert!(y < self.height, "row {y} of a {}-row matrix", self.height);
        let start = y * self.words_per_row;
        self.words[start..start + self.words_per_row]
            .iter()
            .flat_map(|&word| (0..WORD_BITS).map(move |bit| (word >> bit) & 1 != 0))
            .take(self.width)
    }

    /// The bits of column `x`, from top to bottom.
    ///
    /// # Panics
    ///
    /// Panics if `x` is not below the width.
    pub(crate) fn column(&self, x: usize) -> impl Iterator<Item = bool> + '_ {
        assert!(
            x < self.width,
            "column {x} of a {}-column matrix",
            self.width
        );
        let mask = 1 << (x % WORD_BITS);
        self.words
            .iter()
            .skip(x / WORD_BITS)
            .step_by(self.words_per_row)
            .map(move |&word| word & mask != 0)
    }
}

#[cfg(test)]
impl BitMatrix {
    /// Builds a matrix from one string per row, where `#` is a set bit and `.` a clear one.
    pub(crate) fn parse(rows: &[&str]) -> Self {
        let width = rows.first().map_or(0, |row| row.len());
        let mut matrix = Self::new(width, rows.len());
        for (y, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), width, "row {y} has a different length");
            for (x, cell) in row.bytes().enumerate() {
                match cell {
                    b'#' => matrix.set(x, y),
                    b'.' => {}
                    other => panic!("unexpected cell {:?} in row {y}", char::from(other)),
                }
            }
        }
        matrix
    }

    /// The inverse of [`parse`](Self::parse), for readable assertion failures.
    pub(crate) fn render(&self) -> Vec<String> {
        (0..self.height)
            .map(|y| self.row(y).map(|bit| if bit { '#' } else { '.' }).collect())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{BitMatrix, Point};

    #[test]
    fn new_matrix_is_clear() {
        let matrix = BitMatrix::new(70, 3);
        assert_eq!((matrix.width(), matrix.height()), (70, 3));
        for y in 0..3 {
            for x in 0..70 {
                assert!(!matrix.get(x, y));
            }
        }
    }

    #[test]
    fn empty_matrices_are_allowed() {
        for (width, height) in [(0, 0), (0, 5), (5, 0)] {
            let mut matrix = BitMatrix::new(width, height);
            assert_eq!(matrix.try_get(0, 0), None);
            matrix.invert();
            assert_eq!(matrix, BitMatrix::new(width, height));
        }
    }

    #[test]
    fn set_and_assign_change_single_bits() {
        let mut matrix = BitMatrix::new(130, 4);
        // either side of both word boundaries, and the last column
        for x in [0, 1, 63, 64, 65, 127, 128, 129] {
            matrix.set(x, 2);
            assert!(matrix.get(x, 2), "column {x}");
            assert!(!matrix.get(x, 1) && !matrix.get(x, 3), "column {x}");
        }
        assert_eq!(matrix.row(2).filter(|&bit| bit).count(), 8);

        matrix.assign(64, 2, false);
        assert!(!matrix.get(64, 2));
        assert!(matrix.get(63, 2) && matrix.get(65, 2));
        matrix.assign(64, 2, true);
        assert!(matrix.get(64, 2));
    }

    #[test]
    fn reads_outside_the_matrix_are_clear() {
        let mut matrix = BitMatrix::new(5, 3);
        matrix.set_region(0, 0, 5, 3);
        assert_eq!(matrix.try_get(4, 2), Some(true));
        assert_eq!(matrix.try_get(5, 2), None);
        assert_eq!(matrix.try_get(4, 3), None);
        assert!(!matrix.get(5, 0));
        assert!(!matrix.get(0, 3));
        assert!(!matrix.get(usize::MAX, usize::MAX));
    }

    #[test]
    #[should_panic(expected = "outside a 5x3 bit matrix")]
    fn writing_outside_the_matrix_panics() {
        BitMatrix::new(5, 3).set(5, 0);
    }

    #[test]
    fn points_address_the_pixel_they_fall_in() {
        let matrix = BitMatrix::parse(&["..#", "...", "#.."]);
        assert!(matrix.at(Point::new(2.0, 0.0)));
        assert!(matrix.at(Point::new(2.99, 0.99)));
        assert!(!matrix.at(Point::new(1.99, 0.5)));
        assert!(matrix.at(Point::new(0.5, 2.5)));
    }

    #[test]
    fn points_outside_the_matrix_are_not_contained_and_read_clear() {
        let mut matrix = BitMatrix::new(4, 2);
        matrix.set_region(0, 0, 4, 2);
        let outside = [
            Point::new(-0.01, 0.5),
            Point::new(0.5, -0.01),
            Point::new(4.0, 0.5),
            Point::new(0.5, 2.0),
            Point::new(f32::NAN, 0.5),
            Point::new(0.5, f32::NAN),
            Point::new(f32::INFINITY, 0.5),
            Point::new(0.5, f32::NEG_INFINITY),
        ];
        for point in outside {
            assert!(!matrix.contains(point), "{point:?}");
            assert!(!matrix.at(point), "{point:?}");
        }
        for point in [Point::new(0.0, 0.0), Point::new(3.99, 1.99)] {
            assert!(matrix.contains(point), "{point:?}");
            assert!(matrix.at(point), "{point:?}");
        }
    }

    #[test]
    fn set_region_fills_exactly_the_block() {
        let mut matrix = BitMatrix::new(8, 5);
        matrix.set_region(2, 1, 4, 3);
        assert_eq!(
            matrix.render(),
            ["........", "..####..", "..####..", "..####..", "........"]
        );
        matrix.set_region(7, 4, 1, 1);
        assert!(matrix.get(7, 4));
        matrix.set_region(0, 0, 0, 0);
        assert!(!matrix.get(0, 0));
    }

    #[test]
    #[should_panic(expected = "outside a 8x5 bit matrix")]
    fn set_region_must_fit() {
        BitMatrix::new(8, 5).set_region(6, 0, 3, 1);
    }

    #[test]
    fn invert_flips_every_bit() {
        let mut matrix = BitMatrix::parse(&["#..", ".#.", "..#"]);
        matrix.invert();
        assert_eq!(matrix.render(), [".##", "#.#", "##."]);
    }

    /// Inverting used to flip the unused bits of each row's last word as well, so a matrix
    /// inverted twice no longer compared equal to itself built another way.
    #[test]
    fn invert_leaves_row_padding_clear() {
        for width in [1, 63, 64, 65, 100, 128] {
            let mut inverted = BitMatrix::new(width, 3);
            inverted.invert();

            let mut filled = BitMatrix::new(width, 3);
            filled.set_region(0, 0, width, 3);
            assert_eq!(inverted, filled, "width {width}");

            inverted.invert();
            assert_eq!(inverted, BitMatrix::new(width, 3), "width {width}");
        }
    }

    #[test]
    fn rows_and_columns_iterate_in_order() {
        let matrix = BitMatrix::parse(&["#.#.", "..##", "#..."]);
        assert_eq!(
            matrix.row(0).collect::<Vec<_>>(),
            [true, false, true, false]
        );
        assert_eq!(
            matrix.row(1).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        assert_eq!(matrix.column(0).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(matrix.column(3).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    #[should_panic(expected = "row 3 of a 3-row matrix")]
    fn row_must_exist() {
        let _ = BitMatrix::new(4, 3).row(3);
    }

    #[test]
    #[should_panic(expected = "column 4 of a 4-column matrix")]
    fn column_must_exist() {
        let _ = BitMatrix::new(4, 3).column(4);
    }

    #[test]
    fn parse_and_render_round_trip() {
        let rows = ["#..#", ".##.", "...."];
        assert_eq!(BitMatrix::parse(&rows).render(), rows);
    }

    /// A matrix up to three words wide, with the positions of its set bits.
    fn matrix_and_bits() -> impl Strategy<Value = (BitMatrix, Vec<(usize, usize)>)> {
        (1_usize..150, 1_usize..6).prop_flat_map(|(width, height)| {
            prop::collection::vec((0..width, 0..height), 0..40).prop_map(move |bits| {
                let mut matrix = BitMatrix::new(width, height);
                for &(x, y) in &bits {
                    matrix.set(x, y);
                }
                (matrix, bits)
            })
        })
    }

    proptest! {
        #[test]
        fn exactly_the_set_bits_read_back((matrix, bits) in matrix_and_bits()) {
            for y in 0..matrix.height() {
                for x in 0..matrix.width() {
                    prop_assert_eq!(matrix.get(x, y), bits.contains(&(x, y)));
                }
            }
        }

        #[test]
        fn rows_and_columns_agree_with_get((matrix, _) in matrix_and_bits()) {
            for y in 0..matrix.height() {
                let row: Vec<bool> = matrix.row(y).collect();
                let expected: Vec<bool> = (0..matrix.width()).map(|x| matrix.get(x, y)).collect();
                prop_assert_eq!(row, expected);
            }
            for x in 0..matrix.width() {
                let column: Vec<bool> = matrix.column(x).collect();
                let expected: Vec<bool> = (0..matrix.height()).map(|y| matrix.get(x, y)).collect();
                prop_assert_eq!(column, expected);
            }
        }

        #[test]
        fn inverting_twice_restores_the_matrix((matrix, _) in matrix_and_bits()) {
            let mut inverted = matrix.clone();
            inverted.invert();
            for y in 0..matrix.height() {
                for x in 0..matrix.width() {
                    prop_assert_ne!(inverted.get(x, y), matrix.get(x, y));
                }
            }
            inverted.invert();
            prop_assert_eq!(inverted, matrix);
        }
    }
}
