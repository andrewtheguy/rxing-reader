use crate::bits::BitMatrix;
use crate::image::LumaImage;

/// Brightness levels are grouped into this many buckets of equal width.
const BUCKETS: usize = 32;
/// Width of one bucket, in brightness levels.
const BUCKET_WIDTH: usize = 256 / BUCKETS;
/// Dark and light peaks at most this many buckets apart are too close to tell the two apart.
const MIN_PEAK_SEPARATION: usize = BUCKETS / 16;

/// Splits the image into black and white around a single brightness threshold, chosen from
/// the valley between the dark and the light peak of a brightness histogram.
///
/// It is fast, but one threshold for the whole image cannot follow shadows or gradients.
/// Returns `None` when the image has too little contrast to pick a threshold.
pub(crate) fn global_histogram(image: &LumaImage<'_>) -> Option<BitMatrix> {
    if image.width() == 0 || image.height() == 0 {
        return None;
    }
    let black_point = estimate_black_point(&sample_histogram(image))?;

    let mut matrix = BitMatrix::new(image.width(), image.height());
    for (y, row) in image.rows().enumerate() {
        for (x, &pixel) in row.iter().enumerate() {
            if usize::from(pixel) < black_point {
                matrix.set(x, y);
            }
        }
    }
    Some(matrix)
}

/// Counts brightness levels over the middle three fifths of four evenly spaced rows.
///
/// Sampling a few rows is far cheaper than reading the whole image and proved more robust
/// than sampling a diagonal.
fn sample_histogram(image: &LumaImage<'_>) -> [u64; BUCKETS] {
    let (width, height) = (image.width(), image.height());
    let mut histogram = [0; BUCKETS];
    for fifth in 1..5 {
        let row = image.row(height * fifth / 5);
        for &pixel in &row[width / 5..width * 4 / 5] {
            histogram[usize::from(pixel) / BUCKET_WIDTH] += 1;
        }
    }
    histogram
}

/// Picks the brightness below which a pixel counts as black, or `None` if the histogram does
/// not show two well separated peaks.
///
/// Counts are `u64` so that the scores below cannot overflow, whatever the image size and
/// the target's pointer width.
fn estimate_black_point(histogram: &[u64; BUCKETS]) -> Option<usize> {
    // `max_by_key` keeps the last of several equal maxima; reversing keeps the first instead
    let tallest = |score: &dyn Fn(usize) -> u64| (0..BUCKETS).rev().max_by_key(|&x| score(x));

    let first_peak = tallest(&|x| histogram[x])?;
    let peak_count = histogram[first_peak];

    // The second peak is the tallest one that is also far from the first: weighting by the
    // squared distance favours distant peaks.
    let distance_squared = |x: usize| {
        let distance = x.abs_diff(first_peak) as u64;
        distance * distance
    };
    let second_peak = tallest(&|x| histogram[x] * distance_squared(x))?;

    let (dark_peak, light_peak) = (first_peak.min(second_peak), first_peak.max(second_peak));
    if light_peak - dark_peak <= MIN_PEAK_SEPARATION {
        return None;
    }

    // The threshold goes in the valley between the peaks: a bucket that is low, far from the
    // dark peak and close to the light one. Of equally good buckets the brightest wins.
    let valley = (dark_peak + 1..=light_peak).max_by_key(|&x| {
        distance_from(x, dark_peak).pow(2)
            * distance_from(light_peak, x)
            * (peak_count - histogram[x])
    })?;

    Some(valley * BUCKET_WIDTH)
}

/// `to - from` as a `u64`, for bucket indices with `from <= to`.
fn distance_from(to: usize, from: usize) -> u64 {
    // bucket indices are below `BUCKETS`
    (to - from) as u64
}

#[cfg(test)]
mod tests {
    use super::{BUCKETS, estimate_black_point, global_histogram};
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

    fn histogram(counts: &[(usize, u64)]) -> [u64; BUCKETS] {
        let mut histogram = [0; BUCKETS];
        for &(bucket, count) in counts {
            histogram[bucket] = count;
        }
        histogram
    }

    #[test]
    fn dark_and_light_halves_are_separated() {
        let image = image_from(40, 20, |x, _| if x < 20 { 30 } else { 220 });
        let matrix = global_histogram(&image).unwrap();
        for y in 0..20 {
            for x in 0..40 {
                assert_eq!(matrix.get(x, y), x < 20, "({x}, {y})");
            }
        }
    }

    #[test]
    fn threshold_does_not_depend_on_absolute_brightness() {
        // a dim image: "white" is mid grey, "black" slightly darker than that
        let image = image_from(40, 20, |x, _| if x % 8 < 4 { 60 } else { 130 });
        let matrix = global_histogram(&image).unwrap();
        for x in 0..40 {
            assert_eq!(matrix.get(x, 7), x % 8 < 4, "column {x}");
        }
    }

    #[test]
    fn images_without_contrast_cannot_be_binarized() {
        assert_eq!(global_histogram(&image_from(40, 20, |_, _| 0)), None);
        assert_eq!(global_histogram(&image_from(40, 20, |_, _| 16)), None);
        // two levels, but in neighbouring buckets
        let faint = image_from(40, 20, |x, _| if x < 20 { 100 } else { 110 });
        assert_eq!(global_histogram(&faint), None);
    }

    /// With a single peak the darkest bucket stands in for the missing dark one, so an evenly
    /// lit image is all background.
    #[test]
    fn evenly_lit_images_are_all_white() {
        for level in [40, 128, 255] {
            let matrix = global_histogram(&image_from(40, 20, |_, _| level)).unwrap();
            assert_eq!(matrix, crate::bits::BitMatrix::new(40, 20), "level {level}");
        }
    }

    #[test]
    fn empty_images_cannot_be_binarized() {
        for (width, height) in [(0, 0), (0, 10), (10, 0)] {
            let image = LumaImage::new(Vec::new(), width, height).unwrap();
            assert_eq!(global_histogram(&image), None);
        }
    }

    #[test]
    fn tiny_images_do_not_panic() {
        // too narrow for the sampled middle section to hold a pixel
        assert_eq!(global_histogram(&image_from(1, 1, |_, _| 0)), None);
        let small = image_from(4, 1, |x, _| if x < 2 { 0 } else { 255 });
        let matrix = global_histogram(&small).unwrap();
        assert_eq!(
            matrix.row(0).collect::<Vec<_>>(),
            [true, true, false, false]
        );
    }

    #[test]
    fn black_point_lies_between_the_peaks() {
        let black_point = estimate_black_point(&histogram(&[(3, 500), (28, 900)])).unwrap();
        assert!((4 * 8..=28 * 8).contains(&black_point), "{black_point}");
    }

    #[test]
    fn black_point_sits_near_the_light_peak() {
        // An empty valley: every bucket in it is equally low, so position decides. The score
        // grows with the squared distance from the dark peak, which pulls the threshold
        // towards the light side and keeps anti-aliased edge pixels black.
        let black_point = estimate_black_point(&histogram(&[(2, 1000), (30, 1000)])).unwrap();
        assert_eq!(black_point, 21 * 8);
    }

    #[test]
    fn black_point_avoids_populated_buckets() {
        // a busy bucket inside the valley is never chosen over its emptier neighbours
        let spec = [(2, 1000), (20, 900), (21, 900), (22, 900), (30, 1000)];
        let black_point = estimate_black_point(&histogram(&spec)).unwrap();
        assert!(
            ![20 * 8, 21 * 8, 22 * 8].contains(&black_point),
            "{black_point}"
        );
    }

    #[test]
    fn it_does_not_matter_which_peak_is_taller() {
        let dark_taller = estimate_black_point(&histogram(&[(4, 900), (25, 300)]));
        let light_taller = estimate_black_point(&histogram(&[(4, 300), (25, 900)]));
        assert!(dark_taller.is_some());
        assert!(light_taller.is_some());
    }

    #[test]
    fn peaks_must_be_more_than_two_buckets_apart() {
        assert_eq!(
            estimate_black_point(&histogram(&[(10, 500), (12, 500)])),
            None
        );
        assert!(estimate_black_point(&histogram(&[(10, 500), (13, 500)])).is_some());
        assert_eq!(estimate_black_point(&histogram(&[(2, 500)])), None);
        assert!(estimate_black_point(&histogram(&[(3, 500)])).is_some());
        assert_eq!(estimate_black_point(&[0; BUCKETS]), None);
    }

    /// The valley score multiplies a count by up to 31² · 31. With counts held in a 32-bit
    /// `usize` that overflowed for rows wider than about 60 000 pixels.
    #[test]
    fn counts_from_very_wide_images_do_not_overflow() {
        let wide = estimate_black_point(&histogram(&[(1, 3_000_000_000), (30, 4_000_000_000)]));
        let narrow = estimate_black_point(&histogram(&[(1, 3), (30, 4)]));
        assert_eq!(wide, narrow);
        assert_eq!(
            estimate_black_point(&[u64::from(u32::MAX); BUCKETS]),
            estimate_black_point(&[1; BUCKETS])
        );
    }
}
