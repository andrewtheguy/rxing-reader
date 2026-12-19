//! Working out how a symbol lies in an image from its three finder patterns, and reading its
//! modules.

use crate::{
    bits::BitMatrix,
    geometry::{EdgeLine, Line, PerspectiveTransform, Point, Quadrilateral},
    qr::Version,
};

use super::{
    concentric::{FinderPattern, Outline, Shape, outline_center, ring_corners},
    cursor::{Cursor, EdgeStop, Side},
    finder::FinderPatternSet,
    pattern::{RUNS, is_finder_pattern},
    sampler::{Region, sample_grid},
};

/// The number of modules along a side of the smallest and of the largest symbol.
const MIN_DIMENSION: usize = 21;
const MAX_DIMENSION: usize = 177;

/// How far the dimension estimated from the finder patterns may be from the one the version
/// information of the symbol gives.
const MAX_DIMENSION_ERROR: usize = 8;

/// The centre of a finder pattern is this many modules from the two nearest sides of the
/// symbol, and the centre of the bottom-right alignment pattern this many further in.
const FINDER_CENTER: f32 = 3.5;
const ALIGNMENT_INSET: Point = Point::new(3.0, 3.0);

/// The distance between the points an alignment pattern is searched from, in module widths.
const ALIGNMENT_SEARCH_STEP: f32 = 2.25;

/// The points around an estimate that an alignment pattern is searched from, as multiples of
/// [`ALIGNMENT_SEARCH_STEP`]: the estimate itself, then its nearest neighbours.
const ALIGNMENT_SEARCH_OFFSETS: [Point; 9] = [
    Point::new(0.0, 0.0),
    Point::new(0.0, -1.0),
    Point::new(0.0, 1.0),
    Point::new(-1.0, 0.0),
    Point::new(1.0, 0.0),
    Point::new(-1.0, -1.0),
    Point::new(1.0, -1.0),
    Point::new(1.0, 1.0),
    Point::new(-1.0, 1.0),
];

/// Reads the modules of the symbol with the given finder patterns.
///
/// Returns `None` if the patterns turn out not to be the corners of a symbol that lies
/// within the image. The modules returned are those of a symbol only if they decode.
pub(crate) fn sample_symbol(image: &BitMatrix, set: &FinderPatternSet) -> Option<BitMatrix> {
    let (top_left, top_right, bottom_left) = (set.top_left, set.top_right, set.bottom_left);

    let estimate = SizeEstimate::best_of(
        SizeEstimate::between(image, top_left, top_right),
        SizeEstimate::between(image, top_left, bottom_left),
    )?;
    let mut dimension = usize::try_from(estimate.dimension).ok()?;
    // an estimate that is further off is contradicted by the version information
    if !(MIN_DIMENSION..=MAX_DIMENSION + MAX_DIMENSION_ERROR).contains(&dimension) {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a module is a few pixels wide, and the whole part is what is wanted"
    )]
    let module_size = (estimate.module_size + 1.0) as i32;

    // The fourth corner of the mapping: the bottom-right alignment pattern if it can be
    // found or worked out, else the corner of the parallelogram the finder patterns span.
    let has_alignment_pattern = dimension > MIN_DIMENSION;
    let (corner, corner_inset) =
        match locate_fourth_corner(image, set, module_size, has_alignment_pattern)? {
            FourthCorner::At(corner) => (corner, ALIGNMENT_INSET),
            FourthCorner::Unknown => (
                top_right.center - top_left.center + bottom_left.center,
                Point::default(),
            ),
        };
    let pixels = Quadrilateral([
        top_left.center,
        top_right.center,
        corner,
        bottom_left.center,
    ]);
    let mut to_image = module_transform(dimension, corner_inset, &pixels)?;

    if dimension < Version::dimension_of(Version::FIRST_WITH_INFORMATION) {
        let whole = Region {
            columns: 0..dimension,
            rows: 0..dimension,
            to_image,
        };
        return sample_grid(image, dimension, &[whole]);
    }

    let version = read_version(image, dimension, &to_image)?;
    if version.dimension().abs_diff(dimension) > MAX_DIMENSION_ERROR {
        return None;
    }
    if version.dimension() != dimension {
        dimension = version.dimension();
        to_image = module_transform(dimension, corner_inset, &pixels)?;
    }

    // the alignment patterns form a grid; find or estimate the centre of each in the image
    let modules: Vec<usize> = version
        .alignment_centers()
        .iter()
        .map(|&center| usize::from(center))
        .collect();
    let grid = locate_alignment_grid(image, set, &modules, module_size, dimension, to_image)?;
    sample_grid(image, dimension, &grid_regions(&modules, &grid)?)
}

/// Finds or estimates where the centre of each alignment pattern is in the image.
///
/// `modules` are the rows, and columns, of the centres in the symbol; `to_image` is the
/// mapping from the modules of the symbol to the image as the finder patterns give it.
fn locate_alignment_grid(
    image: &BitMatrix,
    set: &FinderPatternSet,
    modules: &[usize],
    module_size: i32,
    dimension: usize,
    mut to_image: PerspectiveTransform,
) -> Option<AlignmentGrid> {
    let (top_left, top_right, bottom_left) = (set.top_left, set.top_right, set.bottom_left);
    let last = modules.len().checked_sub(1)?;
    let project = |x: usize, y: usize, to_image: &PerspectiveTransform| {
        to_image.apply(Point::pixel_center(modules[x], modules[y]))
    };
    let mut grid = AlignmentGrid::new(modules.len());

    // Three corners of the grid are inside finder patterns: on the corner of the dark ring
    // that points into the symbol.
    for (x, y, finder) in [
        (0, 0, top_left),
        (0, last, bottom_left),
        (last, 0, top_right),
    ] {
        let projected = project(x, y, &to_image)?;
        grid.set(x, y, projected);
        if let Some(corners) = ring_corners(image, finder.center, finder.size, 2) {
            for corner in corners.0 {
                if corner.distance(projected) < finder.size as f32 / 2.0 {
                    grid.set(x, y, corner);
                }
            }
        }
    }

    // search for each remaining pattern where its found neighbours say it is
    for y in 0..=last {
        for x in 0..=last {
            if grid.get(x, y).is_some() {
                continue;
            }
            let best_guess =
                |x: usize, y: usize| grid.get(x, y).or_else(|| project(x, y, &to_image));
            let guess = if x == 0 || y == 0 {
                best_guess(x, y)?
            } else {
                best_guess(x - 1, y)? + best_guess(x, y - 1)? - best_guess(x - 1, y - 1)?
            };
            if let Some(found) = locate_alignment_pattern(image, module_size, guess) {
                grid.set(x, y, found);
            }
        }
    }

    // then again where the line through two found patterns in its row crosses the one
    // through two in its column, and settle for the crossing itself if nothing is there
    for y in 0..=last {
        for x in 0..=last {
            if grid.get(x, y).is_some() {
                continue;
            }
            let in_row = nearest_two(x, last, |x| grid.get(x, y));
            let in_column = nearest_two(y, last, |y| grid.get(x, y));
            if let (Some([a, b]), Some([c, d])) = (in_row, in_column) {
                let guess = Line::through(a, b)?.intersection(&Line::through(c, d)?)?;
                let found = locate_alignment_pattern(image, module_size, guess);
                grid.set(x, y, found.unwrap_or(guess));
            }
        }
    }

    // whatever is still missing comes from the overall mapping, improved by the
    // bottom-right pattern if that one is known
    if let Some(corner) = grid.get(last, last) {
        let pixels = Quadrilateral([
            top_left.center,
            top_right.center,
            corner,
            bottom_left.center,
        ]);
        to_image = module_transform(dimension, ALIGNMENT_INSET, &pixels)?;
    }
    for y in 0..=last {
        for x in 0..=last {
            if grid.get(x, y).is_none() {
                grid.set(x, y, project(x, y, &to_image)?);
            }
        }
    }

    Some(grid)
}

/// The regions that the cells of the grid of alignment patterns divide a symbol into.
///
/// Every cell is sampled with its own mapping; the outer cells reach to the border of the
/// symbol.
fn grid_regions(modules: &[usize], grid: &AlignmentGrid) -> Option<Vec<Region>> {
    let last = modules.len().checked_sub(1)?;
    let mut regions = Vec::with_capacity(last * last);
    for y in 0..last {
        for x in 0..last {
            let (left, right) = (modules[x], modules[x + 1]);
            let (top, bottom) = (modules[y], modules[y + 1]);
            let cell = Quadrilateral([
                Point::pixel_center(left, top),
                Point::pixel_center(right, top),
                Point::pixel_center(right, bottom),
                Point::pixel_center(left, bottom),
            ]);
            let corners = Quadrilateral([
                grid.get(x, y)?,
                grid.get(x + 1, y)?,
                grid.get(x + 1, y + 1)?,
                grid.get(x, y + 1)?,
            ]);
            regions.push(Region {
                columns: left.saturating_sub(usize::from(x == 0) * 6)
                    ..right + usize::from(x == last - 1) * 7,
                rows: top.saturating_sub(usize::from(y == 0) * 6)
                    ..bottom + usize::from(y == last - 1) * 7,
                to_image: PerspectiveTransform::between(&cell, &corners)?,
            });
        }
    }
    Some(regions)
}

/// The centres of the alignment patterns of a symbol in the image, as far as they are known.
struct AlignmentGrid {
    side: usize,
    centers: Vec<Option<Point>>,
}

impl AlignmentGrid {
    fn new(side: usize) -> Self {
        Self {
            side,
            centers: vec![None; side * side],
        }
    }

    fn get(&self, x: usize, y: usize) -> Option<Point> {
        self.centers[y * self.side + x]
    }

    fn set(&mut self, x: usize, y: usize, center: Point) {
        self.centers[y * self.side + x] = Some(center);
    }
}

/// The first two points that `known` has for the indices around `index`, nearest first and,
/// at the same distance, the lower index first.
fn nearest_two(
    index: usize,
    last: usize,
    known: impl Fn(usize) -> Option<Point>,
) -> Option<[Point; 2]> {
    let mut first = None;
    for distance in 1..=last {
        let below = index.checked_sub(distance);
        let above = Some(index + distance).filter(|&above| above <= last);
        for point in [below, above].into_iter().flatten().filter_map(&known) {
            match first {
                None => first = Some(point),
                Some(first) => return Some([first, point]),
            }
        }
    }
    None
}

/// The size of a symbol as estimated from two of its finder patterns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SizeEstimate {
    /// The number of modules along a side, corrected to the nearest valid one.
    dimension: i32,
    /// The width of a module in pixels.
    module_size: f64,
    /// By how many modules the dimension had to be corrected.
    correction: i32,
}

impl SizeEstimate {
    /// Estimates the size from the finder patterns at the two ends of one side.
    fn between(image: &BitMatrix, a: FinderPattern, b: FinderPattern) -> Option<Self> {
        let module_size = f64::midpoint(
            module_size_towards(image, a, b)?,
            module_size_towards(image, b, a)?,
        );
        // the centres are seven modules less than a side apart
        #[expect(
            clippy::cast_possible_truncation,
            reason = "rounded already, and a count beyond i32 saturates and is turned down"
        )]
        let modules = (f64::from(a.center.distance(b.center)) / module_size).round() as i32;
        let dimension = modules.saturating_add(7);
        // valid dimensions are one more than a multiple of four
        let correction = 1 - dimension % 4;
        Some(Self {
            dimension: dimension.saturating_add(correction),
            module_size,
            correction: correction.abs(),
        })
    }

    /// The estimate that needed less correction or, if both needed the same, the one of the
    /// larger symbol, `left` if there is no difference.
    fn best_of(top: Option<Self>, left: Option<Self>) -> Option<Self> {
        match (top, left) {
            (Some(top), Some(left)) => {
                let top_is_better = top.correction < left.correction
                    || (top.correction == left.correction && top.dimension > left.dimension);
                Some(if top_is_better { top } else { left })
            }
            (top, left) => top.or(left),
        }
    }
}

/// The module size of the finder pattern `from`, in pixels, measured along the line to the
/// finder pattern `towards`.
fn module_size_towards(
    image: &BitMatrix,
    from: FinderPattern,
    towards: FinderPattern,
) -> Option<f64> {
    let cursor = Cursor::new(image, from.center, towards.center - from.center);
    if !cursor.is_black() {
        return None;
    }
    let runs = runs_around(cursor, from.size * 2)?;
    if !is_finder_pattern(&runs, None) {
        return None;
    }
    // the pattern is seven modules wide and its three middle runs five: twelve in all
    let steps = 2 * runs.iter().sum::<i32>() - runs[0] - runs[4];
    Some(f64::from(steps) / 12.0 * f64::from(cursor.direction().length()))
}

/// The lengths in steps of the five runs around a cursor along its heading: the one it is
/// in, and two more on either side.
///
/// `range` limits the number of steps taken in total. Like in the reference implementation,
/// the limit no longer holds once it has been used up exactly.
fn runs_around(cursor: Cursor<'_>, range: i32) -> Option<[i32; RUNS]> {
    if range <= 0 {
        return None;
    }
    let mut forward = cursor;
    let mut backward = cursor.reversed();
    let mut budget = range;
    let mut runs = [0; RUNS];
    for offset in 0..=2 {
        for (walker, index) in [(&mut forward, 2 + offset), (&mut backward, 2 - offset)] {
            let limit = (budget > 0).then_some(budget);
            let steps = walker.step_to_edge(1, limit, EdgeStop::After)?;
            runs[index] += steps;
            budget -= steps;
        }
    }
    // the starting pixel has been counted in both directions
    runs[2] -= 1;
    Some(runs)
}

/// What is known of the corner of a symbol that has no finder pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FourthCorner {
    /// The centre of the bottom-right alignment pattern, found or estimated.
    At(Point),
    /// Nothing better than the parallelogram that the finder patterns span.
    Unknown,
}

/// Looks for the centre of the bottom-right alignment pattern of a symbol, or estimates
/// where it would be.
///
/// The estimate is where the lines along the sides of the bottom-left and the top-right
/// finder pattern cross. Returns `None` if the symbol cannot be sampled at all.
fn locate_fourth_corner(
    image: &BitMatrix,
    set: &FinderPatternSet,
    module_size: i32,
    has_alignment_pattern: bool,
) -> Option<FourthCorner> {
    let (top_left, top_right, bottom_left) = (set.top_left, set.top_right, set.bottom_left);

    // the dark bar of each pattern that faces the top-left one, along both of its sides
    let bar = [Outline::after_edge(2), Outline::before_edge(3)];
    let trace =
        |from: FinderPattern, side: Outline| trace_edge(image, from.center, top_left.center, side);
    let (Some(left_near), Some(left_far), Some(right_near), Some(right_far)) = (
        trace(bottom_left, bar[0]),
        trace(bottom_left, bar[1]),
        trace(top_right, bar[0]),
        trace(top_right, bar[1]),
    ) else {
        return Some(FourthCorner::Unknown);
    };

    // the middle lines of the two bars cross in the centre of the alignment pattern
    let crossing = (left_near.line().intersection(right_near.line())?
        + left_far.line().intersection(right_far.line())?)
        / 2.0;

    let located = if has_alignment_pattern {
        locate_alignment_pattern(image, module_size, crossing)
    } else {
        None
    };
    let corner = located
        .filter(|&located| image.contains(located))
        .or_else(|| {
            // the crossing itself is only trusted where the alternative, a parallelogram, is
            // known to be wrong or the lines are known to be precise
            let lines = [&left_near, &left_far, &right_near, &right_far];
            (tilt(set) > 1.1 || lines.iter().all(|line| line.is_high_res())).then_some(crossing)
        });
    Some(
        corner
            .filter(|&corner| image.contains(corner))
            .map_or(FourthCorner::Unknown, FourthCorner::At),
    )
}

/// Fits a line to the side of the finder pattern around `from` that faces `towards`.
///
/// `side` selects the pixels that are followed: one of the two sides of the dark bar.
fn trace_edge(image: &BitMatrix, from: Point, towards: Point, side: Outline) -> Option<EdgeLine> {
    let mut cursor = Cursor::new(image, from, towards - from);
    let inward = cursor.back();
    cursor.step_to_edge(side.edge, None, side.stop)?;
    if side.stop == EdgeStop::Before {
        cursor.turn_back();
    }

    // Find the pixel next to this one that has the edge straight behind it. On a slanted
    // edge that takes a few steps back.
    let mut edge = Cursor::new(image, cursor.position, cursor.direction().main_direction());
    while edge.edge_towards(edge.back()) != Some(true) {
        if edge.edge_towards(edge.left()) == Some(true) {
            edge.turn_right();
        } else if edge.edge_towards(edge.right()) == Some(true) {
            edge.turn_left();
        } else if !edge.step_by(-1.0) {
            // left the image without meeting the edge again
            return None;
        }
    }

    // follow the edge both ways, as far as the edge is from the centre
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a distance within the image, and the whole part is what is wanted"
    )]
    let reach = (cursor.position - from).max_abs_component() as i32;
    let mut points = Vec::new();
    for direction in [Side::Left, Side::Right] {
        let mut walker = Cursor::new(image, edge.position, edge.towards(direction));
        let mut steps_left = reach;
        loop {
            points.push(walker.position.centered());
            steps_left -= 1;
            if steps_left <= 0 || !walker.step_along_edge(direction, true) {
                break;
            }
        }
    }
    EdgeLine::fit(points, inward, 1.0)
}

/// The ratio between the sizes of the largest and the smallest finder pattern: how much
/// nearer to the camera one side of the symbol is than another.
fn tilt(set: &FinderPatternSet) -> f64 {
    let sizes = [set.bottom_left.size, set.top_left.size, set.top_right.size];
    let smallest = sizes.into_iter().fold(i32::MAX, i32::min);
    let largest = sizes.into_iter().fold(i32::MIN, i32::max);
    f64::from(largest) / f64::from(smallest)
}

/// The mapping from the modules of a symbol to the image, given where the centres of its
/// finder patterns and a point near its fourth corner are in the image.
///
/// `pixels` has them clockwise from the top left. The fourth one is the point `corner_inset`
/// modules further in than where the centre of a fourth finder pattern would be.
fn module_transform(
    dimension: usize,
    corner_inset: Point,
    pixels: &Quadrilateral,
) -> Option<PerspectiveTransform> {
    let far = dimension as f32 - FINDER_CENTER;
    let mut modules = Quadrilateral::rectangle(FINDER_CENTER, FINDER_CENTER, far, far);
    modules[2] -= corner_inset;
    PerspectiveTransform::between(&modules, pixels)
}

/// Looks for the centre of an alignment pattern near `estimate`.
///
/// An alignment pattern is a dark module in a light ring in a dark ring. It is found where
/// both sides of the light ring are closed loops around the same point.
fn locate_alignment_pattern(image: &BitMatrix, module_size: i32, estimate: Point) -> Option<Point> {
    let around_dot = Outline::after_edge(1);
    let within_dark_ring = Outline::before_edge(2);

    ALIGNMENT_SEARCH_OFFSETS.into_iter().find_map(|offset| {
        let start = estimate + module_size as f32 * ALIGNMENT_SEARCH_STEP * offset;
        // wherever the search starts in the pattern, this leads into its dot
        let dot = outline_center(image, start, module_size * 3, around_dot, Shape::Any)?;
        if !image.at(dot) {
            return None;
        }
        let inner = outline_center(image, dot, module_size, around_dot, Shape::AroundCenter)?;
        let outer = outline_center(
            image,
            dot,
            module_size * 3,
            within_dark_ring,
            Shape::AroundCenter,
        )?;
        (inner.distance(outer) < module_size as f32 / 2.0).then(|| (inner + outer) / 2.0)
    })
}

/// Reads the version of a symbol of roughly `dimension` modules from its two copies of the
/// version information.
fn read_version(
    image: &BitMatrix,
    dimension: usize,
    to_image: &PerspectiveTransform,
) -> Option<&'static Version> {
    // six rows of three modules left of the top-right finder pattern, and the same block
    // mirrored along the diagonal above the bottom-left one
    let columns = dimension.checked_sub(11)?..=dimension.checked_sub(9)?;
    let read = |mirrored: bool| {
        let mut bits = 0_u32;
        for y in (0..=5).rev() {
            for x in columns.clone().rev() {
                let (column, row) = if mirrored { (y, x) } else { (x, y) };
                let pixel = to_image.apply(Point::pixel_center(column, row))?;
                if !image.contains(pixel) {
                    return None;
                }
                bits = (bits << 1) | u32::from(image.at(pixel));
            }
        }
        Some(bits)
    };
    Version::from_information([read(false), read(true)])
}

#[cfg(test)]
mod tests {
    use super::{
        SizeEstimate, locate_alignment_pattern, module_transform, nearest_two, read_version,
        runs_around, sample_symbol, tilt, trace_edge,
    };
    use crate::{
        bits::BitMatrix,
        detect::{
            concentric::{FinderPattern, Outline},
            cursor::Cursor,
            finder::{FinderPatternSet, find_finder_patterns, group_finder_patterns},
            test_images::{
                draw_alignment_pattern, draw_finder_pattern, fill, render_modules, symbol_modules,
                transposed, turned,
            },
        },
        geometry::{Point, Quadrilateral},
    };

    /// The modules read for every set of finder patterns in the image.
    fn sample_all(image: &BitMatrix) -> Vec<BitMatrix> {
        group_finder_patterns(find_finder_patterns(image, true))
            .iter()
            .filter_map(|set| sample_symbol(image, set))
            .collect()
    }

    fn pattern(x: f32, y: f32, size: i32) -> FinderPattern {
        FinderPattern {
            center: Point::new(x, y),
            size,
        }
    }

    /// The finder patterns of a symbol drawn by [`render_modules`].
    fn corners_of(dimension: usize, scale: usize, quiet: usize) -> FinderPatternSet {
        let near = (quiet as f32 + 3.5) * scale as f32;
        let far = (quiet as f32 + dimension as f32 - 3.5) * scale as f32;
        let size = 7 * i32::try_from(scale).unwrap();
        FinderPatternSet {
            top_left: pattern(near, near, size),
            top_right: pattern(far, near, size),
            bottom_left: pattern(near, far, size),
        }
    }

    #[test]
    fn samples_symbols_of_every_size() {
        // without and with alignment patterns, and with version information
        for version in [1, 2, 6, 7, 13, 14, 27, 40] {
            let modules = symbol_modules(version, b"detect");
            for scale in [3, 4] {
                let image = render_modules(&modules, scale, 4);
                assert!(
                    sample_all(&image).contains(&modules),
                    "version {version} at {scale} pixels per module"
                );
            }
        }
    }

    #[test]
    fn samples_from_exactly_known_finder_patterns() {
        for (version, scale, quiet) in [(1, 5, 2), (2, 3, 1), (7, 3, 0), (20, 2, 4)] {
            let modules = symbol_modules(version, b"0123456789");
            let image = render_modules(&modules, scale, quiet);
            let set = corners_of(modules.width(), scale, quiet);
            assert_eq!(
                sample_symbol(&image, &set).as_ref(),
                Some(&modules),
                "version {version}"
            );
        }
    }

    #[test]
    fn samples_turned_and_mirrored_symbols() {
        for version in [1, 4, 8] {
            let modules = symbol_modules(version, b"turned");
            let mut image = render_modules(&modules, 4, 3);
            for quarter_turns in 0..4 {
                assert!(
                    sample_all(&image).contains(&modules),
                    "version {version} after {quarter_turns} quarter turns"
                );
                // seen in a mirror, the symbol reads mirrored along its diagonal
                assert!(
                    sample_all(&transposed(&image)).contains(&transposed(&modules)),
                    "version {version} mirrored after {quarter_turns} quarter turns"
                );
                image = turned(&image);
            }
        }
    }

    /// Draws a symbol turned by an angle around the middle of a square image.
    fn render_turned(modules: &BitMatrix, scale: f32, degrees: f32, side: usize) -> BitMatrix {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let middle = side as f32 / 2.0;
        let half = modules.width() as f32 / 2.0;
        let mut image = BitMatrix::new(side, side);
        for y in 0..side {
            for x in 0..side {
                let (dx, dy) = (x as f32 + 0.5 - middle, y as f32 + 0.5 - middle);
                let module = Point::new(
                    (dx * cos + dy * sin) / scale + half,
                    (-dx * sin + dy * cos) / scale + half,
                );
                image.assign(x, y, modules.at(module));
            }
        }
        image
    }

    #[test]
    fn samples_symbols_at_an_angle() {
        for (version, degrees) in [(1, 10.0), (3, 25.0), (3, 45.0), (7, -17.0), (10, 200.0)] {
            let modules = symbol_modules(version, b"at an angle");
            let side = modules.width() * 6 * 3 / 2 + 40;
            let image = render_turned(&modules, 6.0, degrees, side);
            assert!(
                sample_all(&image).contains(&modules),
                "version {version} turned by {degrees} degrees"
            );
        }
    }

    #[test]
    fn symbol_cut_off_by_the_image_border_is_not_sampled() {
        let modules = symbol_modules(2, b"cut off");
        let whole = render_modules(&modules, 4, 2);
        let set = corners_of(modules.width(), 4, 2);
        assert!(sample_symbol(&whole, &set).is_some());

        // the same symbol with its last two rows of modules outside the image
        let mut cut = BitMatrix::new(whole.width(), whole.height() - 16);
        for y in 0..cut.height() {
            for x in 0..cut.width() {
                cut.assign(x, y, whole.get(x, y));
            }
        }
        assert_eq!(sample_symbol(&cut, &set), None);
    }

    #[test]
    fn finder_patterns_that_are_not_there_give_no_symbol() {
        let blank = BitMatrix::new(200, 200);
        let set = corners_of(21, 6, 2);
        assert_eq!(sample_symbol(&blank, &set), None);

        // patterns that exist, but too far apart for their size to be one symbol
        let mut image = BitMatrix::new(2200, 2200);
        for (left, top) in [(10, 10), (2100, 10), (10, 2100)] {
            draw_finder_pattern(&mut image, left, top, 2);
        }
        let set = FinderPatternSet {
            top_left: pattern(17.0, 17.0, 14),
            top_right: pattern(2107.0, 17.0, 14),
            bottom_left: pattern(17.0, 2107.0, 14),
        };
        let estimate = SizeEstimate::between(&image, set.top_left, set.top_right);
        assert_eq!(estimate.map(|estimate| estimate.dimension), Some(1053));
        assert_eq!(sample_symbol(&image, &set), None);

        // patterns outside the image, or all in one place
        let image = render_modules(&symbol_modules(1, b"1"), 4, 2);
        let outside = FinderPatternSet {
            top_left: pattern(-50.0, -50.0, 28),
            top_right: pattern(500.0, -50.0, 28),
            bottom_left: pattern(-50.0, 500.0, 28),
        };
        assert_eq!(sample_symbol(&image, &outside), None);
        let same = pattern(22.0, 22.0, 28);
        let collapsed = FinderPatternSet {
            top_left: same,
            top_right: same,
            bottom_left: same,
        };
        assert_eq!(sample_symbol(&image, &collapsed), None);
    }

    #[test]
    fn size_estimate_counts_the_modules_between_finder_patterns() {
        for (version, scale) in [(1, 3), (2, 5), (10, 4), (40, 3)] {
            let modules = symbol_modules(version, b"size");
            let image = render_modules(&modules, scale, 2);
            let set = corners_of(modules.width(), scale, 2);
            for other in [set.top_right, set.bottom_left] {
                let estimate = SizeEstimate::between(&image, set.top_left, other)
                    .unwrap_or_else(|| panic!("version {version}"));
                assert_eq!(usize::try_from(estimate.dimension), Ok(modules.width()));
                assert_eq!(estimate.correction, 0);
                assert!((estimate.module_size - scale as f64).abs() < 0.01);
            }
        }
    }

    #[test]
    fn size_estimate_needs_finder_patterns_at_both_ends() {
        let mut image = BitMatrix::new(120, 40);
        draw_finder_pattern(&mut image, 6, 6, 4);
        let (here, nowhere) = (pattern(20.0, 20.0, 28), pattern(100.0, 20.0, 28));
        assert_eq!(SizeEstimate::between(&image, here, nowhere), None);
        assert_eq!(SizeEstimate::between(&image, nowhere, here), None);
        // a solid block instead of the second pattern
        fill(&mut image, 86, 6, 28, true);
        assert_eq!(SizeEstimate::between(&image, here, nowhere), None);
    }

    #[test]
    fn best_estimate_needs_the_least_correction() {
        let estimate = |dimension, correction| SizeEstimate {
            dimension,
            module_size: 4.0,
            correction,
        };
        let best = |top, left| SizeEstimate::best_of(top, left).map(|best| best.dimension);

        assert_eq!(best(None, None), None);
        assert_eq!(best(Some(estimate(25, 2)), None), Some(25));
        assert_eq!(best(None, Some(estimate(29, 2))), Some(29));
        // less correction wins, whichever side it is on
        assert_eq!(best(Some(estimate(25, 0)), Some(estimate(29, 1))), Some(25));
        assert_eq!(best(Some(estimate(25, 1)), Some(estimate(29, 0))), Some(29));
        // with equal corrections the larger symbol does
        assert_eq!(best(Some(estimate(29, 1)), Some(estimate(25, 1))), Some(29));
        assert_eq!(best(Some(estimate(25, 1)), Some(estimate(29, 1))), Some(29));
    }

    #[test]
    fn dimension_is_corrected_to_a_valid_one() {
        // patterns of 3-pixel modules whose centres are 14 to 17 modules apart
        for (distance, dimension, correction) in [
            (42, 21, 0),
            (45, 21, 1),
            (48, 21, 2),
            (51, 25, 1),
            (54, 25, 0),
        ] {
            let mut image = BitMatrix::new(120, 30);
            draw_finder_pattern(&mut image, 3, 3, 3);
            draw_finder_pattern(&mut image, 3 + distance, 3, 3);
            let (a, b) = (
                pattern(13.5, 13.5, 21),
                pattern(13.5 + distance as f32, 13.5, 21),
            );
            let estimate = SizeEstimate::between(&image, a, b).expect("two finder patterns");
            assert_eq!(
                (estimate.dimension, estimate.correction),
                (dimension, correction),
                "{distance} pixels apart"
            );
        }
    }

    #[test]
    fn runs_are_counted_in_steps_along_the_heading() {
        let mut image = BitMatrix::new(44, 44);
        draw_finder_pattern(&mut image, 8, 8, 4);
        let center = Point::new(22.5, 22.5);

        let along_row = Cursor::new(&image, center, Point::new(1.0, 0.0));
        assert_eq!(runs_around(along_row, 100), Some([4, 4, 12, 4, 4]));
        // from off the middle the runs are the same
        let off_center = Cursor::new(&image, Point::new(17.5, 22.5), Point::new(-1.0, 0.0));
        assert_eq!(runs_around(off_center, 100), Some([4, 4, 12, 4, 4]));
        let diagonal = Cursor::new(&image, center, Point::new(1.0, 1.0));
        assert_eq!(runs_around(diagonal, 100), Some([4, 4, 12, 4, 4]));

        // the range covers the runs up to the last edge
        assert_eq!(runs_around(along_row, 29), Some([4, 4, 12, 4, 4]));
        assert_eq!(runs_around(along_row, 20), None);
        assert_eq!(runs_around(along_row, 0), None);
        assert_eq!(runs_around(along_row, -4), None);

        // a pattern at the image border ends there
        let mut image = BitMatrix::new(28, 28);
        draw_finder_pattern(&mut image, 0, 0, 4);
        let along_row = Cursor::new(&image, Point::new(14.5, 14.5), Point::new(1.0, 0.0));
        assert_eq!(runs_around(along_row, 100), Some([4, 4, 12, 4, 4]));
        // and without a heading there are no runs
        let nowhere = Cursor::new(&image, Point::new(14.5, 14.5), Point::default());
        assert_eq!(runs_around(nowhere, 100), None);
    }

    #[test]
    fn nearest_known_neighbours_come_nearest_first() {
        let point = |index: usize| Point::new(index as f32, 0.0);
        let known = |indices: &'static [usize]| {
            move |index: usize| indices.contains(&index).then(|| point(index))
        };
        assert_eq!(
            nearest_two(3, 6, known(&[0, 1, 2, 4, 5, 6])),
            Some([point(2), point(4)])
        );
        assert_eq!(
            nearest_two(3, 6, known(&[0, 1, 5])),
            Some([point(1), point(5)])
        );
        assert_eq!(
            nearest_two(0, 6, known(&[2, 5, 6])),
            Some([point(2), point(5)])
        );
        assert_eq!(
            nearest_two(6, 6, known(&[0, 3])),
            Some([point(3), point(0)])
        );
        // the index itself does not count
        assert_eq!(nearest_two(3, 6, known(&[3, 4])), None);
        assert_eq!(nearest_two(3, 6, known(&[])), None);
        assert_eq!(nearest_two(0, 0, known(&[0])), None);
    }

    #[test]
    fn tilt_compares_the_largest_with_the_smallest_pattern() {
        let set = |bottom_left, top_left, top_right| FinderPatternSet {
            bottom_left: pattern(0.0, 100.0, bottom_left),
            top_left: pattern(0.0, 0.0, top_left),
            top_right: pattern(100.0, 0.0, top_right),
        };
        assert_eq!(tilt(&set(20, 20, 20)), 1.0);
        assert_eq!(tilt(&set(20, 25, 30)), 1.5);
        assert_eq!(tilt(&set(30, 20, 25)), 1.5);
    }

    #[test]
    fn module_transform_puts_the_finder_patterns_on_their_centres() {
        let pixels = Quadrilateral([
            Point::new(30.0, 40.0),
            Point::new(130.0, 50.0),
            Point::new(120.0, 150.0),
            Point::new(20.0, 140.0),
        ]);
        let close =
            |module: Point, pixel: Point, to_image: &crate::geometry::PerspectiveTransform| {
                let mapped = to_image.apply(module).expect("in front of the camera");
                assert!(
                    mapped.distance(pixel) < 0.01,
                    "{module:?} -> {mapped:?}, not {pixel:?}"
                );
            };

        let to_image = module_transform(25, Point::default(), &pixels).expect("convex");
        close(Point::new(3.5, 3.5), pixels[0], &to_image);
        close(Point::new(21.5, 3.5), pixels[1], &to_image);
        close(Point::new(21.5, 21.5), pixels[2], &to_image);
        close(Point::new(3.5, 21.5), pixels[3], &to_image);

        // with an inset the third point is the centre of the alignment pattern
        let to_image = module_transform(25, Point::new(3.0, 3.0), &pixels).expect("convex");
        close(Point::new(3.5, 3.5), pixels[0], &to_image);
        close(Point::new(18.5, 18.5), pixels[2], &to_image);

        let collapsed = Quadrilateral([Point::new(5.0, 5.0); 4]);
        assert_eq!(module_transform(25, Point::default(), &collapsed), None);
    }

    #[test]
    fn traces_both_sides_of_the_bar_facing_the_other_pattern() {
        let mut image = BitMatrix::new(200, 60);
        draw_finder_pattern(&mut image, 10, 10, 5);
        let (from, towards) = (Point::new(27.5, 27.5), Point::new(180.0, 27.5));

        // the bar is the right side of the pattern: columns 40 to 44
        for (side, column) in [
            (Outline::after_edge(2), 40.5),
            (Outline::before_edge(3), 44.5),
        ] {
            let traced = trace_edge(&image, from, towards, side).expect("an edge");
            for y in [0.0, 27.5, 60.0] {
                assert!(
                    traced.line().distance(Point::new(column, y)) < 0.01,
                    "{side:?}: {traced:?}"
                );
            }
        }
    }

    #[test]
    fn edge_lines_of_two_patterns_cross_at_the_alignment_pattern() {
        // version 2: the centre of the alignment pattern is at module (18.5, 18.5)
        let modules = symbol_modules(2, b"crossing");
        let image = render_modules(&modules, 6, 2);
        let set = corners_of(25, 6, 2);
        let trace = |from: FinderPattern, side| {
            trace_edge(&image, from.center, set.top_left.center, side).expect("an edge")
        };
        let crossing = |side| {
            let (left, right) = (trace(set.bottom_left, side), trace(set.top_right, side));
            left.line()
                .intersection(right.line())
                .expect("lines that cross")
        };
        let near = crossing(Outline::after_edge(2));
        let far = crossing(Outline::before_edge(3));
        let expected = Point::new((2.0 + 18.5) * 6.0, (2.0 + 18.5) * 6.0);
        // a walk that reaches the corner of the ring picks up a pixel of the next side, so
        // the lines are good to a fraction of a pixel only
        assert!(
            ((near + far) / 2.0).distance(expected) < 1.0,
            "{near:?} {far:?}"
        );
    }

    /// Following an edge used to go on forever once it led out of the image.
    #[test]
    fn edge_that_leaves_the_image_is_not_traced() {
        // one dark pixel; the second "edge" on the way down and to the right is the bottom
        // border of the image, and stepping back along the row never returns into it
        let mut image = BitMatrix::new(40, 10);
        image.set(2, 8);
        let (from, towards) = (Point::new(2.5, 8.5), Point::new(30.5, 14.5));
        assert_eq!(
            trace_edge(&image, from, towards, Outline::after_edge(2)),
            None
        );
        // nor is there a third edge
        assert_eq!(
            trace_edge(&image, from, towards, Outline::before_edge(3)),
            None
        );

        // no edge at all, and no direction to look in
        let blank = BitMatrix::new(40, 10);
        assert_eq!(
            trace_edge(&blank, from, towards, Outline::after_edge(2)),
            None
        );
        assert_eq!(trace_edge(&image, from, from, Outline::after_edge(2)), None);
    }

    #[test]
    fn locates_an_alignment_pattern_near_the_estimate() {
        let mut image = BitMatrix::new(80, 80);
        draw_alignment_pattern(&mut image, 30, 26, 4);
        let center = Point::new(40.0, 36.0);

        // from anywhere within the search pattern around the estimate
        for (dx, dy) in [
            (0.0, 0.0),
            (1.5, -1.0),
            (-7.0, 3.0),
            (9.0, 9.0),
            (-11.0, -6.0),
        ] {
            let estimate = center + Point::new(dx, dy);
            assert_eq!(
                locate_alignment_pattern(&image, 4, estimate),
                Some(center),
                "from {estimate:?}"
            );
        }
        // too far away
        assert_eq!(
            locate_alignment_pattern(&image, 4, Point::new(10.0, 10.0)),
            None
        );
        assert_eq!(
            locate_alignment_pattern(&image, 4, Point::new(-40.0, 300.0)),
            None
        );
        // module sizes that do not fit the pattern
        assert_eq!(locate_alignment_pattern(&image, 1, center), None);
        assert_eq!(locate_alignment_pattern(&image, 0, center), None);
    }

    #[test]
    fn shapes_that_are_no_alignment_patterns_are_not_located() {
        let center = Point::new(40.0, 36.0);

        // a dot without a ring around it
        let mut dot = BitMatrix::new(80, 80);
        fill(&mut dot, 38, 34, 4, true);
        assert_eq!(locate_alignment_pattern(&dot, 4, center), None);

        // a ring that is open on one side
        let mut open = BitMatrix::new(80, 80);
        draw_alignment_pattern(&mut open, 30, 26, 4);
        fill(&mut open, 46, 34, 4, false);
        assert_eq!(locate_alignment_pattern(&open, 4, center), None);

        // a dot far off the middle of its ring
        let mut off_center = BitMatrix::new(80, 80);
        fill(&mut off_center, 22, 22, 36, true);
        fill(&mut off_center, 26, 26, 28, false);
        fill(&mut off_center, 28, 28, 4, true);
        assert_eq!(
            locate_alignment_pattern(&off_center, 4, Point::new(30.0, 30.0)),
            None
        );
    }

    #[test]
    fn reads_the_version_from_either_copy() {
        for version in [7, 8, 23, 40] {
            let modules = symbol_modules(version, b"version");
            let dimension = modules.width();
            let mut image = render_modules(&modules, 3, 1);
            let set = corners_of(dimension, 3, 1);
            let pixels = Quadrilateral([
                set.top_left.center,
                set.top_right.center,
                set.top_right.center - set.top_left.center + set.bottom_left.center,
                set.bottom_left.center,
            ]);
            let to_image = module_transform(dimension, Point::default(), &pixels).expect("square");
            let read = |image: &BitMatrix, dimension| {
                read_version(image, dimension, &to_image).map(crate::qr::Version::number)
            };
            assert_eq!(read(&image, dimension), u8::try_from(version).ok());

            // blot out the copy next to the top-right finder pattern
            let left = (1 + dimension - 11) * 3;
            for row in 0..6 {
                for column in 0..3 {
                    fill(&mut image, left + column * 3, (1 + row) * 3, 3, true);
                }
            }
            assert_eq!(read(&image, dimension), u8::try_from(version).ok());
        }
    }

    #[test]
    fn version_is_not_read_from_noise_or_outside_the_image() {
        let modules = symbol_modules(7, b"version");
        let image = render_modules(&modules, 3, 1);
        let set = corners_of(45, 3, 1);
        let pixels = Quadrilateral([
            set.top_left.center,
            set.top_right.center,
            set.top_right.center - set.top_left.center + set.bottom_left.center,
            set.bottom_left.center,
        ]);
        let to_image = module_transform(45, Point::default(), &pixels).expect("square");
        // read as if the symbol were larger: both blocks are off their places
        assert_eq!(
            read_version(&image, 57, &to_image).map(crate::qr::Version::number),
            None
        );
        // both blocks beyond the image
        assert_eq!(
            read_version(&image, 400, &to_image).map(crate::qr::Version::number),
            None
        );
        // too small a symbol to have the blocks
        assert_eq!(
            read_version(&image, 10, &to_image).map(crate::qr::Version::number),
            None
        );
    }
}
