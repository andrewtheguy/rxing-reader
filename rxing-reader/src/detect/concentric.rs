//! Locating concentric patterns: the nested squares of finder and alignment patterns.
//!
//! Seen from its centre, such a pattern is a dark blob (ring zero) surrounded by rings of
//! alternating colour. The functions here walk around the boundaries of those rings.

use crate::{
    bits::BitMatrix,
    geometry::{Line, Point, Quadrilateral},
};

use super::{
    cursor::{Cursor, EdgeStop, RunCounter, Side},
    pattern::{RUNS, is_finder_pattern},
};

const DOWN: Point = Point::new(0.0, 1.0);
const RIGHT: Point = Point::new(1.0, 0.0);
const DIAGONALS: [Point; 2] = [Point::new(1.0, 1.0), Point::new(1.0, -1.0)];

/// A finder pattern found in an image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FinderPattern {
    pub(crate) center: Point,
    /// The width of the pattern in pixels, averaged over the directions it was measured in.
    pub(crate) size: i32,
}

/// One of the closed loops of pixels around the centre of a concentric pattern.
///
/// Walking away from the centre, the colour changes at the boundary of each ring. An outline
/// runs along one side of the `edge`-th change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outline {
    pub(super) edge: u32,
    pub(super) stop: EdgeStop,
}

impl Outline {
    /// The pixels just beyond the `edge`-th colour change: the innermost ones of ring `edge`.
    pub(crate) const fn after_edge(edge: u32) -> Self {
        Self {
            edge,
            stop: EdgeStop::After,
        }
    }

    /// The pixels just in front of the `edge`-th colour change: the outermost ones of ring
    /// `edge - 1`.
    pub(crate) const fn before_edge(edge: u32) -> Self {
        Self {
            edge,
            stop: EdgeStop::Before,
        }
    }

    /// The number of the ring the outline lies in.
    fn ring(self) -> u32 {
        match self.stop {
            EdgeStop::After => self.edge,
            EdgeStop::Before => self.edge.saturating_sub(1),
        }
    }
}

/// What the loop of an outline has to look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// Any closed loop.
    Any,
    /// A loop that passes the centre on all sides.
    AroundCenter,
}

/// One bit for each of the eight neighbours of a pixel.
const ALL_NEIGHBOURS: u32 = 0b1_1110_1111;

/// The bit for the neighbour at `offset`, whose components are -1, 0 or 1.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the sum is a whole number from 0 to 8"
)]
fn neighbour_bit(offset: Point) -> u32 {
    1 << (4.0 + offset.dot(Point::new(1.0, 3.0))) as u32
}

/// Walks clockwise once around an outline of the pattern around `center`, calling `visit`
/// with every position on the way.
///
/// The outline is entered straight below the centre, at most `range` pixels away. Returns
/// `None` if there is no such outline, if it strays more than `range` pixels from the centre
/// or crosses it, or if it is too long to be the outline of a ring.
fn trace_outline(
    image: &BitMatrix,
    center: Point,
    range: i32,
    outline: Outline,
    mut visit: impl FnMut(Point),
) -> Option<()> {
    if range <= 0 {
        return None;
    }
    let mut cursor = Cursor::new(image, center, DOWN);
    cursor.step_to_edge(outline.edge, Some(range), outline.stop)?;
    // heading clockwise, the edge is towards the centre for the pixels behind it
    cursor.turn_right();
    let edge_side = match outline.stop {
        EdgeStop::After => Side::Right,
        EdgeStop::Before => Side::Left,
    };

    let start = cursor.position;
    let max_length = 8 * i64::from(range);
    let mut length = 0;
    loop {
        visit(cursor.position);
        length += 1;

        if !cursor.step_along_edge(edge_side, false) {
            return None;
        }
        if (cursor.position - center).max_abs_component() > range as f32
            || cursor.position == center
            || length > max_length
        {
            return None;
        }
        if cursor.position == start {
            return Some(());
        }
    }
}

/// The mean of the pixel centres on an outline of the pattern around the pixel `center`
/// falls in, see [`trace_outline`].
pub(crate) fn outline_center(
    image: &BitMatrix,
    center: Point,
    range: i32,
    outline: Outline,
    shape: Shape,
) -> Option<Point> {
    let center = center.floor();
    let mut sum = Point::default();
    let mut count = 0_u32;
    let mut neighbours = 0;
    trace_outline(image, center, range, outline, |position| {
        sum += position.centered();
        count += 1;
        neighbours |= neighbour_bit((position - center).bresenham_direction().floor());
    })?;

    if shape == Shape::AroundCenter && neighbours != ALL_NEIGHBOURS {
        return None;
    }
    Some(sum / count as f32)
}

/// The pixel centres on an outline that passes the centre on all sides, clockwise.
fn outline_points(
    image: &BitMatrix,
    center: Point,
    range: i32,
    outline: Outline,
) -> Option<Vec<Point>> {
    let center = center.floor();
    let mut points = Vec::new();
    let mut neighbours = 0;
    trace_outline(image, center, range, outline, |position| {
        points.push(position.centered());
        neighbours |= neighbour_bit((position - center).bresenham_direction().round());
    })?;

    (neighbours == ALL_NEIGHBOURS).then_some(points)
}

/// Fits a quadrilateral to the outline of a four-sided shape around `center`.
///
/// `points` are the points of the outline in walking order. They are rotated so that the
/// first one is a corner.
fn fit_quadrilateral(center: Point, points: &mut [Point]) -> Option<Quadrilateral> {
    let by_distance_from_center =
        |a: &&Point, b: &&Point| a.distance(center).total_cmp(&b.distance(center));

    // the point farthest from the centre is a corner; start the outline there
    let farthest = *points.iter().max_by(by_distance_from_center)?;
    let first = points.iter().position(|&point| point == farthest)?;
    points.rotate_left(first);
    let points = &*points;
    let count = points.len();

    // the opposite corner is the farthest point in the middle quarter of the outline, and
    // the other two are the points farthest from the diagonal between them
    let opposite = *points[count * 3 / 8..=count * 5 / 8]
        .iter()
        .max_by(by_distance_from_center)?;
    let diagonal = Line::through(farthest, opposite)?;
    let farthest_from_diagonal = |candidates: &[Point]| {
        candidates
            .iter()
            .copied()
            .max_by(|&a, &b| diagonal.distance(a).total_cmp(&diagonal.distance(b)))
    };
    let second = farthest_from_diagonal(&points[count / 8..=count * 3 / 8])?;
    let fourth = farthest_from_diagonal(&points[count * 5 / 8..=count * 7 / 8])?;

    let position_of = |corner: Point| points.iter().position(|&point| point == corner);
    let corners = [
        0,
        position_of(second)?,
        position_of(opposite)?,
        position_of(fourth)?,
    ];

    let mut lines = Vec::with_capacity(4);
    for (index, &corner) in corners.iter().enumerate() {
        // the points strictly between this corner and the next one
        let end = corners.get(index + 1).copied().unwrap_or(count);
        let side = points.get(corner + 1..end)?;
        // the line of the last side is fitted with its starting corner included
        let fitted = if index == 3 { &points[corner..] } else { side };
        let line = Line::fit(fitted, Point::default())?;

        // a side that bulges is not a side of a quadrilateral
        let length = side.len() as f64;
        let max_deviation = (length / 8.0).clamp(1.0, 8.0);
        if length > 3.0
            && side
                .iter()
                .any(|&point| f64::from(line.distance(point)) > max_deviation)
        {
            return None;
        }
        lines.push(line);
    }

    let mut quadrilateral = Quadrilateral([Point::default(); 4]);
    for index in 0..4 {
        quadrilateral[index] = lines[index].intersection(&lines[(index + 1) % 4])?;
    }
    Some(quadrilateral)
}

/// Whether the sides of `quadrilateral` are similar enough for it to be a square seen at an
/// angle, and long enough for the outline of ring number `ring`.
fn is_plausible_square(quadrilateral: &Quadrilateral, ring: u32) -> bool {
    let side =
        |index: usize| f64::from(quadrilateral[index].distance(quadrilateral[(index + 3) % 4]));
    let (mut shortest, mut longest) = (side(0), side(0));
    for index in 1..4 {
        shortest = shortest.min(side(index));
        longest = longest.max(side(index));
    }
    shortest >= f64::from(ring * 2) && shortest > longest / 3.0
}

/// Fits a square to an outline of the pattern around `center`.
fn fit_square(
    image: &BitMatrix,
    center: Point,
    range: i32,
    outline: Outline,
) -> Option<Quadrilateral> {
    let mut points = outline_points(image, center, range, outline)?;
    let square = fit_quadrilateral(center, &mut points)?;
    is_plausible_square(&square, outline.ring()).then_some(square)
}

/// The corners of the square that runs through the middle of ring number `ring` of the
/// pattern around `center`: halfway between the inner and the outer boundary of the ring.
pub(crate) fn ring_corners(
    image: &BitMatrix,
    center: Point,
    range: i32,
    ring: u32,
) -> Option<Quadrilateral> {
    let inner = fit_square(image, center, range, Outline::after_edge(ring))?;
    let outer = fit_square(image, center, range, Outline::before_edge(ring + 1))?;
    Some(Quadrilateral::blend(&inner, &outer))
}

/// The runs of a finder pattern along a line through its centre.
struct Slice {
    runs: [i32; RUNS],
    /// The number of steps from the starting point to the middle of the centre run.
    center_offset: i32,
}

impl Slice {
    /// Measures the five runs around the cursor's position along its heading, which must be
    /// along an axis or a diagonal. The runs may be `range` pixels long in total.
    ///
    /// Returns `None` if the runs do not have the proportions of a finder pattern.
    fn measure(cursor: &Cursor<'_>, range: i32) -> Option<Self> {
        if range <= 0 {
            return None;
        }
        let mut forward = RunCounter::new(cursor)?;
        let mut backward = RunCounter::new(&cursor.reversed())?;
        let mut budget = range;

        let center_forward = forward.step_to_next_edge(budget)?;
        let center_backward = backward.step_to_next_edge(budget)?;
        let mut runs = [0; RUNS];
        // the starting pixel is part of both halves
        runs[2] = center_forward + center_backward - 1;
        budget -= runs[2];

        for offset in 1..=2 {
            for (counter, index) in [(&mut forward, 2 + offset), (&mut backward, 2 - offset)] {
                runs[index] = counter.step_to_next_edge(budget)?;
                budget -= runs[index];
            }
        }

        is_finder_pattern(&runs, None).then_some(Self {
            runs,
            center_offset: runs[2] / 2 - (center_backward - 1),
        })
    }

    fn width(&self) -> i32 {
        self.runs.iter().sum()
    }
}

/// Looks for a finder pattern around `estimate`, a point inside its dark centre.
///
/// `range` limits the search: the pattern may be `range` pixels wide and tall, and its
/// centre may be that far from the estimate.
pub(crate) fn locate_finder_pattern(
    image: &BitMatrix,
    estimate: Point,
    range: i32,
) -> Option<FinderPattern> {
    let mut cursor = Cursor::new(image, estimate.floor(), DOWN);
    let mut widths = [0; 4];

    // along the axes, moving to the middle of the centre run each time
    for (width, direction) in widths.iter_mut().zip([DOWN, RIGHT]) {
        cursor.set_direction(direction);
        let slice = Slice::measure(&cursor, range)?;
        cursor.step_by(slice.center_offset as f32);
        *width = slice.width();
    }
    for (width, direction) in widths[2..].iter_mut().zip(DIAGONALS) {
        cursor.set_direction(direction);
        *width = Slice::measure(&cursor, range * 2)?.width();
    }

    let image_width = i32::try_from(image.width()).unwrap_or(i32::MAX);
    let narrowest = widths.into_iter().fold(image_width, i32::min);
    let widest = widths.into_iter().fold(0, i32::max);
    // a pattern seen at an angle is narrower in one direction, but only so much
    if widest > 5 * narrowest {
        return None;
    }

    Some(FinderPattern {
        center: refine_center(image, cursor.position, range)?,
        size: i32::midpoint(widest, narrowest),
    })
}

/// Finds the exact centre of the finder pattern whose dark centre contains `center`.
fn refine_center(image: &BitMatrix, center: Point, range: i32) -> Option<Point> {
    let blob = Outline::after_edge(1);
    let center = outline_center(image, center, range, blob, Shape::AroundCenter)?;
    if !image.at(center) {
        return None;
    }

    // best: the outline of the light ring agrees with the one of the dark centre
    if let Some(refined) = center_of_both_outlines(image, center, range) {
        return image.at(refined).then_some(refined);
    }
    // the dark centre alone is good enough if it is a clean square
    if fit_square(image, center, range, blob).is_some() {
        return Some(center);
    }
    let refined = center_of_double_cross(image, center.floor(), range)?;
    image.at(refined).then_some(refined)
}

/// Averages `center`, the middle of the outline of the dark centre, with the middle of the
/// outline of the light ring around it. The two may not be far apart.
fn center_of_both_outlines(image: &BitMatrix, center: Point, range: i32) -> Option<Point> {
    let ring = Outline::after_edge(2);
    let ring_center = outline_center(image, center, range, ring, Shape::AroundCenter)?;
    if ring_center.distance(center) > range as f32 / 2.0 / 2.0 {
        return None;
    }
    Some((center + ring_center) / 2.0)
}

/// The mean of the positions of the first three edges in each of eight directions from
/// `center`.
fn center_of_double_cross(image: &BitMatrix, center: Point, range: i32) -> Option<Point> {
    const EDGES: u8 = 3;

    let mean_of_edges = |direction: Point| {
        let mut cursor = Cursor::new(image, center, direction);
        let mut sum = Point::default();
        for _ in 0..EDGES {
            if !cursor.is_inside() {
                return None;
            }
            // an edge that is out of range counts where the search for it ended
            let _ = cursor.step_to_edge(1, Some(range), EdgeStop::After);
            sum += cursor.position.centered() + (cursor.position + cursor.back()).centered();
        }
        Some(sum / f32::from(2 * EDGES))
    };

    let mut sum = Point::default();
    for direction in [DOWN, RIGHT, DIAGONALS[0], DIAGONALS[1]] {
        sum += mean_of_edges(direction)? + mean_of_edges(-direction)?;
    }
    Some(sum / 8.0)
}

#[cfg(test)]
mod tests {
    use super::{
        FinderPattern, Outline, Shape, fit_quadrilateral, is_plausible_square,
        locate_finder_pattern, outline_center, outline_points, ring_corners,
    };
    use crate::{
        bits::BitMatrix,
        detect::test_images::{draw_alignment_pattern, draw_finder_pattern, fill},
        geometry::{Point, Quadrilateral},
    };

    /// A finder pattern with modules of `module` pixels and a quiet zone of two modules.
    fn finder_image(module: usize) -> BitMatrix {
        let mut image = BitMatrix::new(11 * module, 11 * module);
        draw_finder_pattern(&mut image, 2 * module, 2 * module, module);
        image
    }

    fn assert_close(actual: Point, expected: Point, tolerance: f32) {
        assert!(
            actual.distance(expected) <= tolerance,
            "{actual:?} is not within {tolerance} of {expected:?}"
        );
    }

    #[test]
    fn locates_a_finder_pattern_from_anywhere_in_its_centre() {
        for module in [1, 2, 3, 4, 7] {
            let image = finder_image(module);
            let middle = 5.5 * module as f32;
            let range = 3 * 7 * i32::try_from(module).unwrap();
            // every pixel of the dark centre is a valid starting point
            for y in 4 * module..7 * module {
                for x in 4 * module..7 * module {
                    let estimate = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                    let found = locate_finder_pattern(&image, estimate, range)
                        .unwrap_or_else(|| panic!("module {module}, from {estimate:?}"));
                    assert_eq!(found.center, Point::new(middle, middle));
                    // a pattern of an even width has no middle pixel, which leaves one of
                    // the diagonals through the pixel next to it a step short
                    let width = 7 * i32::try_from(module).unwrap();
                    let expected = if module % 2 == 0 { width - 1 } else { width };
                    assert_eq!(found.size, expected);
                }
            }
        }
    }

    #[test]
    fn finder_pattern_needs_all_its_rings() {
        let module = 4;
        let range = 3 * 7 * i32::try_from(module).unwrap();
        let estimate = Point::new(22.0, 22.0);
        assert!(locate_finder_pattern(&finder_image(module), estimate, range).is_some());

        // a plain dark square
        let mut image = BitMatrix::new(44, 44);
        fill(&mut image, 8, 8, 28, true);
        assert_eq!(locate_finder_pattern(&image, estimate, range), None);

        // the dark ring missing
        let mut image = BitMatrix::new(44, 44);
        fill(&mut image, 16, 16, 12, true);
        assert_eq!(locate_finder_pattern(&image, estimate, range), None);

        // the centre one module wide instead of three
        let mut image = BitMatrix::new(44, 44);
        fill(&mut image, 8, 8, 28, true);
        fill(&mut image, 12, 12, 20, false);
        fill(&mut image, 20, 20, 4, true);
        assert_eq!(locate_finder_pattern(&image, estimate, range), None);

        // a gap in the dark ring
        let mut image = finder_image(module);
        fill(&mut image, 8, 20, 4, false);
        assert_eq!(locate_finder_pattern(&image, estimate, range), None);
    }

    #[test]
    fn finder_pattern_search_respects_its_range() {
        let image = finder_image(4);
        let estimate = Point::new(22.0, 22.0);
        assert!(locate_finder_pattern(&image, estimate, 28).is_some());
        assert_eq!(locate_finder_pattern(&image, estimate, 27), None);
        assert_eq!(locate_finder_pattern(&image, estimate, 0), None);
        assert_eq!(locate_finder_pattern(&image, estimate, -5), None);
    }

    #[test]
    fn finder_pattern_search_from_light_or_outside_pixels_finds_nothing() {
        let image = finder_image(4);
        for estimate in [
            Point::new(14.0, 22.0),
            Point::new(2.0, 2.0),
            Point::new(-3.0, 22.0),
            Point::new(22.0, 80.0),
        ] {
            assert_eq!(
                locate_finder_pattern(&image, estimate, 84),
                None,
                "{estimate:?}"
            );
        }
    }

    #[test]
    fn finder_pattern_touching_the_image_border_is_found() {
        let module = 3;
        let mut image = BitMatrix::new(7 * module, 7 * module);
        draw_finder_pattern(&mut image, 0, 0, module);
        let found = locate_finder_pattern(&image, Point::new(10.0, 10.0), 63);
        assert_eq!(
            found,
            Some(FinderPattern {
                center: Point::new(10.5, 10.5),
                size: 21
            })
        );
    }

    #[test]
    fn outlines_are_centred_on_the_pattern() {
        let image = finder_image(4);
        let center = Point::new(22.0, 22.0);
        let off_center = Point::new(18.0, 25.0);
        for outline in [
            Outline::after_edge(1),
            Outline::before_edge(2),
            Outline::after_edge(2),
            Outline::before_edge(3),
        ] {
            for start in [center, off_center] {
                let found = outline_center(&image, start, 30, outline, Shape::AroundCenter);
                assert_eq!(found, Some(center), "{outline:?} from {start:?}");
            }
        }
    }

    #[test]
    fn outline_lengths_match_the_rings() {
        let image = finder_image(4);
        let center = Point::new(22.0, 22.0);
        let length =
            |outline| outline_points(&image, center, 30, outline).map(|points| points.len());
        // the pixels around the dark centre, corners included: a square of 14 pixels
        assert_eq!(length(Outline::after_edge(1)), Some(4 * 13));
        // the outermost pixels of the light ring: a square of 20 pixels
        assert_eq!(length(Outline::before_edge(2)), Some(4 * 19));
        // the innermost pixels of the dark ring: a square of 22 pixels
        assert_eq!(length(Outline::after_edge(2)), Some(4 * 21));
        // the outermost pixels of the dark ring: a square of 28 pixels
        assert_eq!(length(Outline::before_edge(3)), Some(4 * 27));
        // there is no fourth edge within range
        assert_eq!(length(Outline::after_edge(4)), None);
    }

    #[test]
    fn outline_search_respects_its_range() {
        let image = finder_image(4);
        let center = Point::new(22.0, 22.0);
        let around_blob = Outline::after_edge(1);
        let found = |range| outline_center(&image, center, range, around_blob, Shape::Any);
        assert_eq!(found(0), None);
        assert_eq!(found(-1), None);
        // the edge is six steps below the centre pixel
        assert_eq!(found(5), None);
        // found, but the outline's corners are farther away than the range allows
        assert_eq!(found(6), None);
        assert_eq!(found(7), Some(center));
    }

    #[test]
    fn outline_that_does_not_surround_the_centre_is_no_ring() {
        // a dark bar below the starting point: the first edge leads onto the bar, and the
        // walk along its boundary never passes above the starting point
        let mut image = BitMatrix::new(30, 30);
        for x in 5..25 {
            fill(&mut image, x, 16, 1, true);
            fill(&mut image, x, 17, 1, true);
            fill(&mut image, x, 18, 1, true);
        }
        let start = Point::new(15.0, 12.0);
        let outline = Outline::after_edge(1);
        assert_eq!(
            outline_center(&image, start, 40, outline, Shape::Any),
            Some(Point::new(15.0, 17.5))
        );
        assert_eq!(
            outline_center(&image, start, 40, outline, Shape::AroundCenter),
            None
        );
        assert_eq!(outline_points(&image, start, 40, outline), None);
    }

    #[test]
    fn alignment_pattern_outlines_agree() {
        let mut image = BitMatrix::new(40, 40);
        draw_alignment_pattern(&mut image, 10, 12, 4);
        let center = Point::new(20.0, 22.0);
        let inner = outline_center(
            &image,
            center,
            12,
            Outline::after_edge(1),
            Shape::AroundCenter,
        );
        let outer = outline_center(
            &image,
            center,
            12,
            Outline::before_edge(2),
            Shape::AroundCenter,
        );
        assert_eq!(inner, Some(center));
        assert_eq!(outer, Some(center));
    }

    #[test]
    fn ring_corners_run_through_the_middle_of_the_dark_ring() {
        for module in [2, 4, 6] {
            let image = finder_image(module);
            let middle = 5.5 * module as f32;
            let corners = ring_corners(
                &image,
                Point::new(middle, middle),
                7 * i32::try_from(module).unwrap(),
                2,
            )
            .unwrap_or_else(|| panic!("module {module}"));

            // the middle of the dark ring is three modules from the centre
            let reach = 3.0 * module as f32;
            let mut expected = vec![
                Point::new(middle - reach, middle - reach),
                Point::new(middle + reach, middle - reach),
                Point::new(middle + reach, middle + reach),
                Point::new(middle - reach, middle + reach),
            ];
            for corner in corners.0 {
                let nearest = expected
                    .iter()
                    .position(|&point| point.distance(corner) < 0.75)
                    .unwrap_or_else(|| panic!("module {module}: unexpected corner {corner:?}"));
                expected.swap_remove(nearest);
            }
        }
    }

    #[test]
    fn ring_corners_need_a_square_ring() {
        // a round target, large enough for its outline to bulge visibly between any four
        // points picked as corners
        let middle = Point::new(100.0, 100.0);
        let mut image = BitMatrix::new(200, 200);
        for y in 0..200 {
            for x in 0..200 {
                let distance = Point::new(x as f32 + 0.5, y as f32 + 0.5).distance(middle);
                image.assign(x, y, distance < 20.0 || (60.0..75.0).contains(&distance));
            }
        }
        assert!(outline_points(&image, middle, 90, Outline::after_edge(2)).is_some());
        assert!(outline_points(&image, middle, 90, Outline::before_edge(3)).is_some());
        assert_eq!(ring_corners(&image, middle, 90, 2), None);

        // a square ring that is out of range
        assert_eq!(
            ring_corners(&finder_image(4), Point::new(22.0, 22.0), 10, 2),
            None
        );
    }

    /// The outline of an axis-aligned square with the given half side around `center`,
    /// clockwise from the middle of its top side.
    fn square_outline(center: Point, half: i32) -> Vec<Point> {
        let mut points = Vec::new();
        let mut push = |x: i32, y: i32| points.push(center + Point::new(x as f32, y as f32));
        (0..half).for_each(|x| push(x, -half));
        (-half..half).for_each(|y| push(half, y));
        (-half + 1..=half).rev().for_each(|x| push(x, half));
        (-half + 1..=half).rev().for_each(|y| push(-half, y));
        (-half..0).for_each(|x| push(x, -half));
        points
    }

    #[test]
    fn fits_a_quadrilateral_to_a_square_outline() {
        let center = Point::new(50.0, 40.0);
        let mut points = square_outline(center, 10);
        let fitted = fit_quadrilateral(center, &mut points).expect("a square");
        // the outline is rotated to start at a corner, and the corners follow clockwise
        let first = points[0] - center;
        assert_eq!((first.x.abs(), first.y.abs()), (10.0, 10.0));
        let mut expected = first;
        for corner in fitted.0 {
            // a quarter turn clockwise on screen
            expected = Point::new(-expected.y, expected.x);
            assert_close(corner, center + expected, 0.01);
        }
        assert!(is_plausible_square(&fitted, 5));
        assert!(!is_plausible_square(&fitted, 11));
    }

    #[test]
    fn outlines_that_are_no_quadrilaterals_are_rejected() {
        let center = Point::new(50.0, 40.0);
        assert_eq!(fit_quadrilateral(center, &mut []), None);
        assert_eq!(fit_quadrilateral(center, &mut [Point::new(1.0, 1.0)]), None);
        // all points in one place, or on one line
        assert_eq!(
            fit_quadrilateral(center, &mut [center + Point::new(3.0, 0.0); 16]),
            None
        );
        let mut line: Vec<Point> = (0..32).map(|x| Point::new(x as f32, 40.0)).collect();
        assert_eq!(fit_quadrilateral(center, &mut line), None);

        // a circle has no straight sides
        let mut circle: Vec<Point> = (0..400)
            .map(|step| {
                let angle = step as f32 / 400.0 * std::f32::consts::TAU;
                center + Point::new(angle.cos(), angle.sin()) * 100.0
            })
            .collect();
        assert_eq!(fit_quadrilateral(center, &mut circle), None);
    }

    #[test]
    fn elongated_quadrilaterals_are_no_squares() {
        let square = Quadrilateral::rectangle(0.0, 0.0, 10.0, 10.0);
        assert!(is_plausible_square(&square, 0));
        assert!(is_plausible_square(&square, 5));
        assert!(!is_plausible_square(&square, 6));

        let slightly_skewed = Quadrilateral::rectangle(0.0, 0.0, 10.0, 25.0);
        assert!(is_plausible_square(&slightly_skewed, 2));
        let elongated = Quadrilateral::rectangle(0.0, 0.0, 10.0, 31.0);
        assert!(!is_plausible_square(&elongated, 2));
    }
}
