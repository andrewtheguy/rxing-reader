//! Finding the finder patterns of an image and grouping them into symbols.

use crate::{bits::BitMatrix, geometry::Point};

use super::{
    concentric::{FinderPattern, locate_finder_pattern},
    pattern::RunLengths,
};

/// The three finder patterns of one symbol.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FinderPatternSet {
    pub(crate) bottom_left: FinderPattern,
    pub(crate) top_left: FinderPattern,
    pub(crate) top_right: FinderPattern,
}

/// Images with a longer side are not searched: beyond it, pixel coordinates are no longer
/// exact in the single precision arithmetic of the detector.
pub(crate) const MAX_IMAGE_SIDE: usize = 1 << 24;

/// The distance between scanned rows that still hits the three-module centre of the smallest
/// pattern, one pixel per module.
const MIN_ROW_STEP: usize = 3;

/// The largest symbol the fast scan looks for, a version 20 one, in modules.
const MAX_MODULES_FAST: usize = 20 * 4 + 17;

/// How far from a row candidate its pattern is searched for, in candidate widths. The window
/// is this wide because a row through a strongly skewed pattern underestimates its extent.
const SEARCH_RANGE_FACTOR: i32 = 3;

/// Locates the finder patterns in `image`, in the order they are met scanning from the top.
///
/// Unless `try_harder` is set, only rows as far apart as the centre of a finder pattern is
/// tall are scanned, assuming a symbol of at most version 20 that takes up at least a
/// quarter of the image height. With it, every third row is.
pub(crate) fn find_finder_patterns(image: &BitMatrix, try_harder: bool) -> Vec<FinderPattern> {
    if image.width() > MAX_IMAGE_SIDE || image.height() > MAX_IMAGE_SIDE {
        return Vec::new();
    }

    let fast_step = 3 * image.height() / (4 * MAX_MODULES_FAST);
    let step = if try_harder {
        MIN_ROW_STEP
    } else {
        fast_step.max(MIN_ROW_STEP)
    };

    let mut found: Vec<FinderPattern> = Vec::new();
    for y in (step - 1..image.height()).step_by(step) {
        for candidate in RunLengths::of(image.row(y)).finder_candidates() {
            let estimate = Point::new(candidate.center, y as f32 + 0.5);
            // a row through a pattern that is known already
            if found
                .iter()
                .any(|known| estimate.distance(known.center) < known.size as f32 / 2.0)
            {
                continue;
            }
            let width = i32::try_from(candidate.width).unwrap_or(i32::MAX);
            let range = width.saturating_mul(SEARCH_RANGE_FACTOR);
            found.extend(locate_finder_pattern(image, estimate, range));
        }
    }
    found
}

/// The bounds on the number of modules along a side of a symbol, with some slack for the
/// rough estimate they are compared with.
const MIN_PLAUSIBLE_MODULES: f64 = 21.0 * 0.9;
const MAX_PLAUSIBLE_MODULES: f64 = 177.0 * 1.5;

/// Groups finder patterns into the sets that could be the three corners of one symbol.
///
/// The sets with the smallest bottom-left pattern come first and, among those with equally
/// sized ones, the most plausible: those closest to a right isosceles triangle. The order is
/// fully determined by the input.
pub(crate) fn group_finder_patterns(mut patterns: Vec<FinderPattern>) -> Vec<FinderPatternSet> {
    patterns.sort_by_key(|pattern| pattern.size);

    // The distance is scaled by the ratio of the pattern sizes as a very coarse compensation
    // for the shortening of a slanted symbol by the camera projection: the size of a finder
    // pattern is proportional to its distance from the camera. This only works for
    // a.size < b.size < 2 * a.size, see below.
    let squared_distance = |a: &FinderPattern, b: &FinderPattern| {
        let offset = a.center - b.center;
        f64::from(offset.dot(offset)) * (f64::from(b.size) / f64::from(a.size)).powi(2)
    };
    let cos_upper = (45.0_f64 / 180.0 * std::f64::consts::PI).cos();
    let cos_lower = (135.0_f64 / 180.0 * std::f64::consts::PI).cos();

    // each candidate with its deviation from a right isosceles triangle
    let mut sets: Vec<(f64, FinderPatternSet)> = Vec::new();
    for (i, first) in patterns.iter().enumerate() {
        for (j, second) in patterns.iter().enumerate().skip(i + 1) {
            for third in &patterns[j + 1..] {
                let (mut a, mut b, mut c) = (first, second, third);
                // Patterns of too different sizes are not part of the same symbol. The list
                // is sorted, so the rest of the innermost loop can be skipped as well.
                if c.size > a.size * 2 {
                    break;
                }

                // Order the points such that AC is the longest side, the hypotenuse.
                let mut dist_ab2 = squared_distance(a, b);
                let mut dist_bc2 = squared_distance(b, c);
                let mut dist_ac2 = squared_distance(a, c);
                if dist_bc2 >= dist_ab2 && dist_bc2 >= dist_ac2 {
                    (a, b) = (b, a);
                    (dist_bc2, dist_ac2) = (dist_ac2, dist_bc2);
                } else if dist_ab2 >= dist_ac2 && dist_ab2 >= dist_bc2 {
                    (b, c) = (c, b);
                    (dist_ab2, dist_ac2) = (dist_ac2, dist_ab2);
                }
                let dist_ab = dist_ab2.sqrt();
                let dist_bc = dist_bc2.sqrt();

                // the two short sides may not differ more than a tilted symbol explains
                if dist_ab > 2.0 * dist_bc || dist_bc > 2.0 * dist_ab {
                    continue;
                }

                // the module count this arrangement implies must allow for a valid symbol;
                // it may be overestimated, see above
                let module_size = 2.0 * f64::from(a.size + b.size + c.size) / (3.0 * 7.0);
                let module_count = (dist_ab + dist_bc) / module_size + 7.0;
                if !(MIN_PLAUSIBLE_MODULES..=MAX_PLAUSIBLE_MODULES).contains(&module_count) {
                    continue;
                }

                // the angle between AB and BC may not deviate from 90° by more than 45°
                let cos_ab_bc = (dist_ab2 + dist_bc2 - dist_ac2) / (2.0 * dist_ab * dist_bc);
                if cos_ab_bc.is_nan() || cos_ab_bc > cos_upper || cos_ab_bc < cos_lower {
                    continue;
                }

                // In a right isosceles triangle c² = 2a² = 2b². The sum of the two
                // differences grows as the triangle gets less like one.
                let deviation =
                    (dist_ac2 - 2.0 * dist_ab2).abs() + (dist_ac2 - 2.0 * dist_bc2).abs();

                // BC x BA has a positive z component if A is the bottom-left and C the
                // top-right pattern; otherwise they are the other way around.
                if (c.center - b.center).cross(a.center - b.center) < 0.0 {
                    std::mem::swap(&mut a, &mut c);
                }

                sets.push((
                    deviation,
                    FinderPatternSet {
                        bottom_left: *a,
                        top_left: *b,
                        top_right: *c,
                    },
                ));
            }
        }
    }

    sets.sort_by(|(deviation_a, set_a), (deviation_b, set_b)| {
        let size_a = set_a.bottom_left.size;
        let size_b = set_b.bottom_left.size;
        size_a.cmp(&size_b).then(deviation_a.total_cmp(deviation_b))
    });
    sets.into_iter().map(|(_, set)| set).collect()
}

#[cfg(test)]
mod tests {
    use super::{FinderPatternSet, find_finder_patterns, group_finder_patterns};
    use crate::{
        bits::BitMatrix,
        detect::{concentric::FinderPattern, test_images::draw_finder_pattern},
        geometry::Point,
    };

    fn pattern(x: f32, y: f32, size: i32) -> FinderPattern {
        FinderPattern {
            center: Point::new(x, y),
            size,
        }
    }

    /// Five equally sized patterns: an exact right isosceles triple plus two
    /// strays that form further, less regular, candidate triples with it.
    fn patterns_with_several_candidate_sets() -> Vec<FinderPattern> {
        vec![
            pattern(0.0, 0.0, 14),
            pattern(100.0, 0.0, 14),
            pattern(0.0, 100.0, 14),
            pattern(104.0, 109.0, 14),
            pattern(207.0, 3.0, 14),
        ]
    }

    #[test]
    fn finder_pattern_sets_come_out_in_the_same_order_every_time() {
        let reference = group_finder_patterns(patterns_with_several_candidate_sets());
        assert!(
            reference.len() >= 3,
            "the arrangement must yield several candidates, got {}",
            reference.len()
        );
        for _ in 0..50 {
            let again = group_finder_patterns(patterns_with_several_candidate_sets());
            assert_eq!(again, reference);
        }
    }

    #[test]
    fn equally_sized_finder_pattern_sets_are_ordered_most_plausible_first() {
        let sets = group_finder_patterns(patterns_with_several_candidate_sets());
        assert_eq!(
            sets[0],
            FinderPatternSet {
                bottom_left: pattern(0.0, 100.0, 14),
                top_left: pattern(0.0, 0.0, 14),
                top_right: pattern(100.0, 0.0, 14),
            }
        );
    }

    #[test]
    fn finder_pattern_sets_with_a_smaller_bottom_left_pattern_come_first() {
        let patterns = vec![
            // A slightly irregular small triple...
            pattern(0.0, 0.0, 10),
            pattern(52.0, 0.0, 10),
            pattern(0.0, 50.0, 10),
            // ...and an exact large one, far enough away not to mix with it.
            pattern(1000.0, 1000.0, 20),
            pattern(1200.0, 1000.0, 20),
            pattern(1000.0, 1200.0, 20),
        ];
        let sets = group_finder_patterns(patterns);
        let sizes: Vec<i32> = sets.iter().map(|set| set.bottom_left.size).collect();
        assert_eq!(sizes, [10, 20]);
    }

    #[test]
    fn fewer_than_three_patterns_form_no_set() {
        assert_eq!(group_finder_patterns(Vec::new()), []);
        assert_eq!(group_finder_patterns(vec![pattern(0.0, 0.0, 14)]), []);
        let two = vec![pattern(0.0, 0.0, 14), pattern(100.0, 0.0, 14)];
        assert_eq!(group_finder_patterns(two), []);
    }

    #[test]
    fn corners_are_assigned_whatever_the_rotation_of_the_symbol() {
        // the corners of a symbol with its top-left pattern at the origin, turned in steps
        // of 30 degrees
        for step in 0..12 {
            let angle = step as f32 * std::f32::consts::PI / 6.0;
            let (sin, cos) = angle.sin_cos();
            let turned = |x: f32, y: f32| pattern(x * cos - y * sin, x * sin + y * cos, 14);
            let (top_left, top_right, bottom_left) =
                (turned(0.0, 0.0), turned(100.0, 0.0), turned(0.0, 100.0));

            for order in [
                [top_left, top_right, bottom_left],
                [bottom_left, top_left, top_right],
                [top_right, bottom_left, top_left],
            ] {
                assert_eq!(
                    group_finder_patterns(order.to_vec()),
                    [FinderPatternSet {
                        bottom_left,
                        top_left,
                        top_right
                    }],
                    "turned by {} degrees",
                    step * 30
                );
            }
        }
    }

    #[test]
    fn implausible_arrangements_form_no_set() {
        let none =
            |patterns: [FinderPattern; 3]| group_finder_patterns(patterns.to_vec()).is_empty();
        // on one line
        assert!(none([
            pattern(0.0, 0.0, 14),
            pattern(100.0, 0.0, 14),
            pattern(200.0, 0.0, 14)
        ]));
        // one side more than twice as long as the other
        assert!(none([
            pattern(0.0, 0.0, 14),
            pattern(100.0, 0.0, 14),
            pattern(0.0, 210.0, 14)
        ]));
        // too close together for even the smallest symbol
        assert!(none([
            pattern(0.0, 0.0, 14),
            pattern(20.0, 0.0, 14),
            pattern(0.0, 20.0, 14)
        ]));
        // too far apart for even the largest symbol
        assert!(none([
            pattern(0.0, 0.0, 14),
            pattern(600.0, 0.0, 14),
            pattern(0.0, 600.0, 14)
        ]));
        // patterns of too different sizes
        assert!(none([
            pattern(0.0, 0.0, 14),
            pattern(100.0, 0.0, 14),
            pattern(0.0, 100.0, 29)
        ]));
        // all in one place
        assert!(none([pattern(5.0, 5.0, 14); 3]));
    }

    /// An image with finder patterns of four-pixel modules at the given top-left corners.
    /// Their size is measured as 27 pixels: being of an even width they have no middle
    /// pixel, which leaves one diagonal through the pixel next to it a step short.
    fn image_with_patterns(width: usize, height: usize, corners: &[(usize, usize)]) -> BitMatrix {
        let mut image = BitMatrix::new(width, height);
        for &(left, top) in corners {
            draw_finder_pattern(&mut image, left, top, 4);
        }
        image
    }

    #[test]
    fn finds_every_finder_pattern_once() {
        let corners = [(8, 8), (120, 8), (8, 120)];
        let image = image_with_patterns(160, 160, &corners);
        for try_harder in [false, true] {
            let found = find_finder_patterns(&image, try_harder);
            let expected: Vec<FinderPattern> = corners
                .iter()
                .map(|&(left, top)| pattern(left as f32 + 14.0, top as f32 + 14.0, 27))
                .collect();
            assert_eq!(found, expected, "try_harder: {try_harder}");
        }
    }

    #[test]
    fn finds_patterns_at_the_image_border() {
        let image = image_with_patterns(100, 28, &[(0, 0), (72, 0)]);
        let found = find_finder_patterns(&image, false);
        assert_eq!(found, [pattern(14.0, 14.0, 27), pattern(86.0, 14.0, 27)]);
    }

    #[test]
    fn images_without_finder_patterns_yield_nothing() {
        for (width, height) in [(0, 0), (0, 10), (10, 0), (1, 1), (2, 5), (64, 64)] {
            let blank = BitMatrix::new(width, height);
            assert_eq!(find_finder_patterns(&blank, true), [], "{width}x{height}");

            let mut dark = BitMatrix::new(width, height);
            dark.invert();
            assert_eq!(find_finder_patterns(&dark, true), [], "{width}x{height}");
        }

        // stripes have the right runs in every row but no rings
        let mut stripes = BitMatrix::new(70, 70);
        for (left, width) in [(10, 4), (18, 12), (34, 4)] {
            stripes.set_region(left, 0, width, 70);
        }
        assert_eq!(find_finder_patterns(&stripes, true), []);
    }

    #[test]
    fn fast_scan_skips_rows_in_tall_images() {
        // 3 * 1200 / (4 * 97) = 9: rows 8, 17, 26, ... are scanned, so a pattern whose
        // centre covers only rows 30 to 32 is seen by the thorough scan alone
        let image = image_with_patterns(100, 1200, &[(20, 28)]);
        let mut small = BitMatrix::new(100, 1200);
        draw_finder_pattern(&mut small, 20, 28, 1);
        assert_eq!(find_finder_patterns(&image, false).len(), 1);
        assert_eq!(find_finder_patterns(&small, false), []);
        assert_eq!(find_finder_patterns(&small, true), [pattern(23.5, 31.5, 7)]);
    }
}
