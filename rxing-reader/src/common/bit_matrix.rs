/*
 * Copyright 2007 ZXing authors
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use std::fmt;

use anyhow::{Context, Result, bail, ensure};

use crate::{Error, Point, point};

use super::BitArray;

type BaseType = super::BitFieldBaseType;
const BASE_BITS: usize = super::BIT_FIELD_BASE_BITS;
const BASE_SHIFT: usize = super::BIT_FIELD_SHIFT_BITS;

/// Represents a 2D matrix of bits. In function arguments below, and throughout the common
/// module, x is the column position, and y is the row position. The ordering is always x, y.
/// The origin is at the top-left.
///
/// Internally the bits are represented in a 1-D array of 32-bit ints. However, each row begins
/// with a new int. This is done intentionally so that we can copy out a row into a BitArray very
/// efficiently.
///
/// The ordering of bits is row-major. Within each int, the least significant bits are used first,
/// meaning they represent lower x values. This is compatible with BitArray's implementation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BitMatrix {
    width: usize,
    height: usize,
    row_size: usize,
    bits: Vec<BaseType>,
}

impl BitMatrix {
    /// Creates an empty square `BitMatrix`.
    ///
    /// - `dimension`: height and width
    pub(crate) fn with_single_dimension(dimension: usize) -> Result<Self> {
        Self::new(dimension, dimension)
    }

    /// Creates an empty `BitMatrix`.
    ///
    /// - `width`: bit matrix width
    /// - `height`: bit matrix height
    pub(crate) fn new(width: usize, height: usize) -> Result<Self> {
        ensure!(
            width >= 1 && height >= 1,
            Error::invalid_argument(format!(
                "BitMatrix::new: both dimensions must be greater than 0 (got width={width}, height={height})"
            ))
        );
        Ok(Self {
            width,
            height,
            row_size: width.div_ceil(BASE_BITS),
            bits: vec![0; width.div_ceil(BASE_BITS) * height],
        })
    }

    pub(crate) fn parse_strings(
        string_representation: &str,
        set_string: &str,
        unset_string: &str,
    ) -> Result<Self> {
        let mut bits = vec![false; string_representation.chars().count()];
        let mut bits_pos = 0;
        let mut row_start_pos = 0;
        let mut row_length = 0; //-1;
        let mut first_run = true;
        let mut n_rows = 0;
        let mut pos = 0;
        let chars: Vec<char> = string_representation.chars().collect();
        while pos < chars.len() {
            if chars[pos] == '\n' || chars[pos] == '\r' {
                if bits_pos > row_start_pos {
                    if first_run {
                        first_run = false;
                        row_length = bits_pos - row_start_pos;
                    } else if bits_pos - row_start_pos != row_length {
                        let this_row_length = bits_pos - row_start_pos;
                        bail!(Error::invalid_argument(format!(
                            "parse_strings: row lengths do not match (row {n_rows} has {this_row_length} cells, expected {row_length})"
                        )));
                    }
                    row_start_pos = bits_pos;
                    n_rows += 1;
                }
                pos += 1;
            } else if string_representation[pos..].starts_with(set_string) {
                pos += set_string.len();
                bits[bits_pos] = true;
                bits_pos += 1;
            } else if string_representation[pos..].starts_with(unset_string) {
                pos += unset_string.len();
                bits[bits_pos] = false;
                bits_pos += 1;
            } else {
                bail!(Error::invalid_argument(format!(
                    "illegal character encountered: {}",
                    &string_representation[pos..]
                )));
            }
        }

        // no EOL at end?
        if bits_pos > row_start_pos {
            if first_run {
                row_length = bits_pos - row_start_pos;
            } else if bits_pos - row_start_pos != row_length {
                let this_row_length = bits_pos - row_start_pos;
                bail!(Error::invalid_argument(format!(
                    "parse_strings: final row lengths do not match (row {n_rows} has {this_row_length} cells, expected {row_length})"
                )));
            }
            n_rows += 1;
        }

        let mut matrix =
            BitMatrix::new(row_length, n_rows).context("building parsed bit matrix")?;
        for (i, bit) in bits.iter().enumerate().take(bits_pos) {
            if *bit {
                matrix.set(i % row_length, i / row_length);
            }
        }
        Ok(matrix)
    }

    /// Gets the requested bit, where true means black.
    ///
    /// x The horizontal component (i.e. which column)
    /// y The vertical component (i.e. which row)
    /// returns the value of given bit in matrix, or false if the requested point is out of bounds of the image
    #[inline(always)]
    pub(crate) fn get(&self, x: usize, y: usize) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let offset = self.offset(y, x);
        ((self.bits[offset] >> (x & BASE_SHIFT)) & 1) != 0
    }

    #[inline(always)]
    pub(crate) fn at_point(&self, point: Point) -> bool {
        self.try_at_point(point).unwrap_or(false)
    }

    #[inline(always)]
    pub(crate) fn at_index<T: Into<usize>>(&self, index: T) -> bool {
        self.at_point(self.calculate_point_from_index(index.into()))
    }

    #[inline(always)]
    fn calculate_point_from_index(&self, index: usize) -> Point {
        let row = index / self.width();
        let column = index % self.width();
        point(column as f32, row as f32)
    }

    #[inline(always)]
    fn offset(&self, y: usize, x: usize) -> usize {
        y * self.row_size + (x / BASE_BITS)
    }

    pub(crate) fn try_get(&self, x: usize, y: usize) -> Option<bool> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = self.offset(y, x);
        Some(((self.bits[offset] >> (x & BASE_SHIFT)) & 1) != 0)
    }

    #[inline(always)]
    pub(crate) fn try_at_point(&self, point: Point) -> Option<bool> {
        if !point.x.is_finite() || !point.y.is_finite() || point.x < 0.0 || point.y < 0.0 {
            return None;
        }
        self.try_get(point.x as usize, point.y as usize)
    }

    /// Sets the given bit to true.
    ///
    /// - `x`: The horizontal component (i.e. which column)
    /// - `y`: The vertical component (i.e. which row)
    #[inline(always)]
    pub(crate) fn set(&mut self, x: usize, y: usize) {
        let offset = self.offset(y, x);
        self.bits[offset] |= 1 << (x & BASE_SHIFT);
    }

    #[inline(always)]
    pub(crate) fn set_bool(&mut self, x: usize, y: usize, value: bool) {
        if value {
            self.set(x, y)
        } else {
            self.unset(x, y)
        }
    }

    #[inline(always)]
    pub(crate) fn unset(&mut self, x: usize, y: usize) {
        let offset = self.offset(y, x);
        self.bits[offset] &= !(1 << (x & BASE_SHIFT));
    }

    /// Flips every bit in the matrix.
    pub(crate) fn flip_self(&mut self) {
        let max = self.bits.len();
        for bit_set in self.bits.iter_mut().take(max) {
            *bit_set = !*bit_set;
        }
    }

    /// Sets a square region of the bit matrix to true.
    ///
    /// - `left`: The horizontal position to begin at (inclusive)
    /// - `top`: The vertical position to begin at (inclusive)
    /// - `width`: The width of the region
    /// - `height`: The height of the region
    pub(crate) fn set_region(
        &mut self,
        left: usize,
        top: usize,
        width: usize,
        height: usize,
    ) -> Result<()> {
        ensure!(
            height >= 1 && width >= 1,
            Error::invalid_argument(format!(
                "set_region: width and height must be at least 1 (got width={width}, height={height})"
            ))
        );
        let right = left.checked_add(width).with_context(|| {
            Error::invalid_argument(format!(
                "set_region: left + width overflowed (left={left}, width={width})"
            ))
        })?;
        let bottom = top.checked_add(height).with_context(|| {
            Error::invalid_argument(format!(
                "set_region: top + height overflowed (top={top}, height={height})"
            ))
        })?;
        ensure!(
            bottom <= self.height && right <= self.width,
            Error::invalid_argument(format!(
                "set_region: region (left={left}, top={top}, width={width}, height={height} -> right={right}, bottom={bottom}) does not fit inside matrix {}x{}",
                self.width, self.height,
            ))
        );
        for y in top..bottom {
            let offset = y * self.row_size;
            for x in left..right {
                self.bits[offset + (x / BASE_BITS)] |= 1 << (x & BASE_SHIFT);
            }
        }
        Ok(())
    }

    /// A fast method to retrieve one row of data from the matrix as a BitArray.
    ///
    /// - `y`: The row to retrieve
    ///
    /// Returns the requested row as a new [`BitArray`].
    pub(crate) fn row(&self, y: usize) -> BitArray {
        let mut rw = BitArray::with_size(self.width);

        let offset = y * self.row_size;
        for x in 0..self.row_size {
            rw.set_bulk(x * BASE_BITS, self.bits[offset + x]);
        }
        rw
    }

    /// Returns a column of the bit matrix.
    ///
    /// The current implementation may be very slow.
    pub(crate) fn column(&self, x: usize) -> BitArray {
        let mut cw = BitArray::with_size(self.height);

        for y in 0..self.height {
            if self.get(x, y) {
                cw.set(y)
            }
        }

        cw
    }

    #[inline(always)]
    pub(crate) const fn width(&self) -> usize {
        self.width
    }

    #[inline(always)]
    pub(crate) const fn height(&self) -> usize {
        self.height
    }

    /// - `set_string`: representation of a set bit
    /// - `unset_string`: representation of an unset bit
    ///
    /// Returns string representation of entire matrix utilizing given strings.
    pub(crate) fn to_string(&self, set_string: &str, unset_string: &str) -> String {
        self.build_to_string(set_string, unset_string, "\n")
    }

    /// - `set_string`: representation of a set bit
    /// - `unset_string`: representation of an unset bit
    /// - `line_separator`: newline character in string representation
    ///
    /// Returns string representation of entire matrix utilizing given strings and line separator.
    fn build_to_string(
        &self,
        set_string: &str,
        unset_string: &str,
        line_separator: &str,
    ) -> String {
        let mut result =
            String::with_capacity(self.height.saturating_mul(self.width.saturating_add(1)));
        for y in 0..self.height {
            for x in 0..self.width {
                result.push_str(if self.get(x, y) {
                    set_string
                } else {
                    unset_string
                });
            }
            result.push_str(line_separator);
        }
        result
    }

    #[inline(always)]
    pub(crate) fn is_in(&self, p: Point) -> bool {
        self.is_in_with_border(p, 0)
    }

    #[inline(always)]
    pub(crate) fn is_in_with_border(&self, p: Point, b: i32) -> bool {
        b as f32 <= p.x
            && p.x < self.width() as f32 - b as f32
            && b as f32 <= p.y
            && p.y < self.height() as f32 - b as f32
    }
}

impl fmt::Display for BitMatrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_string("X ", "  "))
    }
}

impl TryFrom<&str> for BitMatrix {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> std::prelude::v1::Result<Self, Self::Error> {
        Self::parse_strings(value, "X", " ")
    }
}

impl From<&BitMatrix> for Vec<bool> {
    fn from(value: &BitMatrix) -> Self {
        let mut arr = vec![false; value.width * value.height];
        for x in 0..value.width {
            for y in 0..value.height {
                let insert_pos = (y * value.width) + x;
                arr[insert_pos] = value.get(x, y);
            }
        }
        arr
    }
}
