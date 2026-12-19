use std::borrow::Cow;

/// Why a pixel buffer could not be used as an image.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ImageError {
    /// The number of bytes the dimensions call for does not fit in `usize`.
    #[error("image dimensions {width}x{height} are too large")]
    DimensionsOverflow {
        /// The width that was given, in pixels.
        width: usize,
        /// The height that was given, in pixels.
        height: usize,
    },
    /// The buffer length does not match the dimensions.
    #[error("pixel buffer holds {actual} bytes, but the dimensions call for {expected}")]
    LengthMismatch {
        /// The number of bytes that the dimensions call for.
        expected: usize,
        /// The number of bytes in the buffer.
        actual: usize,
    },
}

/// An 8-bit greyscale image: one byte per pixel, `0` black to `255` white, rows from top to
/// bottom with no padding between them.
///
/// The buffer length always equals `width * height`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LumaImage<'a> {
    data: Cow<'a, [u8]>,
    width: usize,
    height: usize,
}

impl<'a> LumaImage<'a> {
    /// Wraps a greyscale buffer, borrowed or owned.
    ///
    /// # Errors
    ///
    /// Returns an error if `data` is not exactly `width * height` bytes long.
    pub fn new(
        data: impl Into<Cow<'a, [u8]>>,
        width: usize,
        height: usize,
    ) -> Result<Self, ImageError> {
        let data = data.into();
        let expected = width
            .checked_mul(height)
            .ok_or(ImageError::DimensionsOverflow { width, height })?;
        if data.len() != expected {
            return Err(ImageError::LengthMismatch {
                expected,
                actual: data.len(),
            });
        }
        Ok(Self {
            data,
            width,
            height,
        })
    }

    /// Converts an RGBA buffer (four bytes per pixel, alpha ignored) to greyscale using the
    /// ITU-R BT.601 luma weights.
    ///
    /// # Errors
    ///
    /// Returns an error if `rgba` is not exactly `width * height * 4` bytes long.
    pub fn from_rgba(
        rgba: &[u8],
        width: usize,
        height: usize,
    ) -> Result<LumaImage<'static>, ImageError> {
        let expected = width
            .checked_mul(height)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(ImageError::DimensionsOverflow { width, height })?;
        if rgba.len() != expected {
            return Err(ImageError::LengthMismatch {
                expected,
                actual: rgba.len(),
            });
        }
        let (pixels, _) = rgba.as_chunks::<4>();
        let data = pixels
            .iter()
            .map(|&[red, green, blue, _alpha]| {
                let weighted =
                    u32::from(red) * 299 + u32::from(green) * 587 + u32::from(blue) * 114;
                // the weights sum to 1000, so the rounded quotient is at most 255
                u8::try_from((weighted + 500) / 1000).unwrap_or(u8::MAX)
            })
            .collect();
        Ok(LumaImage {
            data: Cow::Owned(data),
            width,
            height,
        })
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    /// The pixels, row by row.
    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The pixels of row `y`, from left to right.
    ///
    /// # Panics
    ///
    /// Panics if `y` is not below the height.
    pub(crate) fn row(&self, y: usize) -> &[u8] {
        assert!(y < self.height, "row {y} of a {}-row image", self.height);
        &self.data[y * self.width..][..self.width]
    }

    /// The rows from top to bottom.
    pub(crate) fn rows(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.height).map(|y| self.row(y))
    }

    /// Shrinks the image by an integer factor, averaging each `factor` × `factor` block of
    /// pixels into one. Pixels on the right and bottom that do not fill a whole block are
    /// dropped.
    ///
    /// # Panics
    ///
    /// Panics if `factor` is zero.
    pub(crate) fn downscaled(&self, factor: usize) -> LumaImage<'static> {
        assert!(factor > 0, "cannot downscale by a factor of zero");
        let width = self.width / factor;
        let height = self.height / factor;
        let area = factor * factor;

        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            let block_rows = &self.data[y * factor * self.width..][..factor * self.width];
            for x in 0..width {
                let sum: usize = block_rows
                    .chunks_exact(self.width)
                    .flat_map(|row| &row[x * factor..][..factor])
                    .map(|&pixel| usize::from(pixel))
                    .sum();
                // rounded mean of bytes, so at most 255
                data.push(u8::try_from((sum + area / 2) / area).unwrap_or(u8::MAX));
            }
        }
        LumaImage {
            data: Cow::Owned(data),
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{ImageError, LumaImage};

    #[test]
    fn wraps_borrowed_and_owned_buffers() {
        let pixels = [1, 2, 3, 4, 5, 6];
        let borrowed = LumaImage::new(&pixels[..], 3, 2).unwrap();
        assert_eq!((borrowed.width(), borrowed.height()), (3, 2));
        assert_eq!(borrowed.data(), pixels);
        assert!(matches!(borrowed.data, Cow::Borrowed(_)));

        let owned = LumaImage::new(pixels.to_vec(), 2, 3).unwrap();
        assert_eq!((owned.width(), owned.height()), (2, 3));
        assert!(matches!(owned.data, Cow::Owned(_)));
    }

    #[test]
    fn rejects_buffers_of_the_wrong_length() {
        assert_eq!(
            LumaImage::new(vec![0; 5], 3, 2),
            Err(ImageError::LengthMismatch {
                expected: 6,
                actual: 5
            })
        );
        assert_eq!(
            LumaImage::new(vec![0; 7], 3, 2),
            Err(ImageError::LengthMismatch {
                expected: 6,
                actual: 7
            })
        );
        assert_eq!(
            LumaImage::from_rgba(&[0; 15], 2, 2),
            Err(ImageError::LengthMismatch {
                expected: 16,
                actual: 15
            })
        );
    }

    #[test]
    fn rejects_dimensions_that_overflow() {
        assert_eq!(
            LumaImage::new(Vec::new(), usize::MAX, 2),
            Err(ImageError::DimensionsOverflow {
                width: usize::MAX,
                height: 2
            })
        );
        // width * height fits, but four bytes per pixel do not
        assert_eq!(
            LumaImage::from_rgba(&[], usize::MAX / 2, 1),
            Err(ImageError::DimensionsOverflow {
                width: usize::MAX / 2,
                height: 1
            })
        );
    }

    #[test]
    fn errors_describe_the_problem() {
        let length = LumaImage::new(vec![0; 5], 3, 2).unwrap_err();
        assert_eq!(
            length.to_string(),
            "pixel buffer holds 5 bytes, but the dimensions call for 6"
        );
        let overflow = LumaImage::new(Vec::new(), usize::MAX, 2).unwrap_err();
        assert!(overflow.to_string().ends_with("x2 are too large"));
    }

    #[test]
    fn empty_images_are_valid() {
        for (width, height) in [(0, 0), (0, 4), (4, 0)] {
            let image = LumaImage::new(Vec::new(), width, height).unwrap();
            assert_eq!(image.rows().map(<[u8]>::len).sum::<usize>(), 0);
            assert_eq!(image.downscaled(3).data(), []);
        }
    }

    #[test]
    fn rows_are_slices_of_the_buffer() {
        let image = LumaImage::new(vec![1, 2, 3, 4, 5, 6], 3, 2).unwrap();
        assert_eq!(image.row(0), [1, 2, 3]);
        assert_eq!(image.row(1), [4, 5, 6]);
        assert_eq!(image.rows().collect::<Vec<_>>(), [[1, 2, 3], [4, 5, 6]]);
    }

    #[test]
    #[should_panic(expected = "row 2 of a 2-row image")]
    fn row_must_exist() {
        let image = LumaImage::new(vec![0; 6], 3, 2).unwrap();
        let _ = image.row(2);
    }

    #[test]
    fn rgba_is_weighted_by_perceived_brightness() {
        let rgba = [
            [255, 0, 0, 255],     // red
            [0, 255, 0, 255],     // green
            [0, 0, 255, 255],     // blue
            [255, 255, 255, 255], // white
            [0, 0, 0, 255],       // black
            [128, 128, 128, 255], // grey keeps its level
            [255, 255, 255, 0],   // alpha is ignored
            [10, 200, 30, 7],
        ]
        .concat();
        let image = LumaImage::from_rgba(&rgba, 4, 2).unwrap();
        assert_eq!((image.width(), image.height()), (4, 2));
        // (10 * 299 + 200 * 587 + 30 * 114 + 500) / 1000 = 124
        assert_eq!(image.data(), [76, 150, 29, 255, 0, 128, 255, 124]);
    }

    #[test]
    fn downscaling_averages_blocks_and_rounds_to_nearest() {
        #[rustfmt::skip]
        let image = LumaImage::new(vec![
            10, 20,   0,   0,
            30, 40,   0,   1,
            255, 255, 1,   1,
            255, 255, 1,   0,
        ], 4, 4).unwrap();
        let half = image.downscaled(2);
        assert_eq!((half.width(), half.height()), (2, 2));
        // 100 / 4 = 25, 1 / 4 rounds to 0, 1020 / 4 = 255, 3 / 4 rounds to 1
        assert_eq!(half.data(), [25, 0, 255, 1]);
    }

    #[test]
    fn downscaling_drops_incomplete_blocks() {
        let mut pixels = vec![9; 7 * 5];
        // the last column and the last two rows do not fill a 3x3 block
        for y in 0..5 {
            for x in 0..7 {
                if x >= 6 || y >= 3 {
                    pixels[y * 7 + x] = 200;
                }
            }
        }
        let third = LumaImage::new(pixels, 7, 5).unwrap().downscaled(3);
        assert_eq!((third.width(), third.height()), (2, 1));
        assert_eq!(third.data(), [9, 9]);
    }

    #[test]
    fn downscaling_by_one_copies_the_image() {
        let image = LumaImage::new(vec![1, 2, 3, 4, 5, 6], 3, 2).unwrap();
        assert_eq!(image.downscaled(1), image);
    }

    #[test]
    fn downscaling_below_one_pixel_gives_an_empty_image() {
        let tiny = LumaImage::new(vec![7; 4], 2, 2).unwrap().downscaled(3);
        assert_eq!((tiny.width(), tiny.height()), (0, 0));
        assert_eq!(tiny.data(), []);
    }
}
