use super::Point;

/// Determinant magnitude below which two lines count as parallel.
///
/// Normals have unit length, so the determinant is the sine of the angle between the lines.
/// `f32::EPSILON` would be too tight for coefficients fitted to pixel-scale coordinates.
const PARALLEL_EPSILON: f32 = 1e-6;

/// How far a fitted line may be extrapolated, see [`EdgeLine::is_high_res`].
const HIGH_RES_MIN_STEPS: f32 = 2.0;
const HIGH_RES_MIN_LENGTH: f32 = 50.0;

/// An infinite line, stored as the unit normal `n` and offset `c` of `n · p = c`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Line {
    normal: Point,
    offset: f32,
}

impl Line {
    /// The line through two points, or `None` if they coincide.
    pub(crate) fn through(a: Point, b: Point) -> Option<Self> {
        Self::fit(&[a, b], Point::default())
    }

    /// The least-squares line through `points`: the one minimising the summed squared
    /// distances, or `None` if the points do not spread out enough to define a direction.
    ///
    /// Of its two normals the line takes the one pointing the same way as `inward`, so that
    /// [`signed_distance`](Self::signed_distance) is positive on that side. An `inward` along
    /// the line (or zero) leaves the choice open.
    pub(crate) fn fit(points: &[Point], inward: Point) -> Option<Self> {
        if points.is_empty() {
            return None;
        }
        // the point count is far below the range where f32 stops being exact
        let mean = points.iter().sum::<Point>() / points.len() as f32;

        let (mut sum_xx, mut sum_yy, mut sum_xy) = (0.0_f32, 0.0_f32, 0.0_f32);
        for &point in points {
            let d = point - mean;
            sum_xx += d.x * d.x;
            sum_yy += d.y * d.y;
            sum_xy += d.x * d.y;
        }

        // Both candidates below are normals of the same line; taking the one built from the
        // larger variance keeps the division well conditioned for steep and for flat lines.
        let mut normal = if sum_yy >= sum_xx {
            Point::new(sum_yy, -sum_xy)
        } else {
            Point::new(sum_xy, -sum_xx)
        };
        let length = (normal.x * normal.x + normal.y * normal.y).sqrt();
        if length <= f32::EPSILON {
            return None;
        }
        normal = normal / length;
        if inward.dot(normal) < 0.0 {
            normal = -normal;
        }

        Some(Self {
            normal,
            offset: normal.dot(mean),
        })
    }

    /// Distance from the line to `point`, positive on the side the normal points to.
    pub(crate) fn signed_distance(&self, point: Point) -> f32 {
        self.normal.dot(point) - self.offset
    }

    pub(crate) fn distance(&self, point: Point) -> f32 {
        self.signed_distance(point).abs()
    }

    /// Where the two lines cross, or `None` if they are parallel or nearly so.
    pub(crate) fn intersection(&self, other: &Self) -> Option<Point> {
        let determinant = self.normal.cross(other.normal);
        if determinant.abs() < PARALLEL_EPSILON {
            return None;
        }
        Some(Point::new(
            (self.offset * other.normal.y - self.normal.y * other.offset) / determinant,
            (self.normal.x * other.offset - self.offset * other.normal.x) / determinant,
        ))
    }
}

/// A line fitted to points sampled along an edge in an image, after discarding the samples
/// that strayed from it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EdgeLine {
    line: Line,
    is_high_res: bool,
}

impl EdgeLine {
    /// Fits a line to `points`, repeatedly dropping outliers and refitting until none remain.
    ///
    /// `inward` points from the edge into the shape it bounds. A sample is an outlier when it
    /// lies more than `max_distance` inside the fitted line or more than twice that outside.
    /// Returns `None` if the samples never define a line.
    pub(crate) fn fit(mut points: Vec<Point>, inward: Point, max_distance: f32) -> Option<Self> {
        let inward = inward.normalized();
        let mut line = Line::fit(&points, inward)?;
        loop {
            let before = points.len();
            points.retain(|&point| {
                let distance = line.signed_distance(point);
                !(distance > max_distance || distance < -2.0 * max_distance)
            });
            if points.len() == before {
                break;
            }
            line = Line::fit(&points, inward)?;
        }

        Some(Self {
            line,
            is_high_res: is_high_res(&points),
        })
    }

    pub(crate) fn line(&self) -> &Line {
        &self.line
    }

    /// Whether the samples the line rests on span enough pixels for it to be extrapolated.
    ///
    /// A short line that is almost horizontal or vertical is dominated by pixel aliasing.
    pub(crate) fn is_high_res(&self) -> bool {
        self.is_high_res
    }
}

fn is_high_res(points: &[Point]) -> bool {
    let Some(&first) = points.first() else {
        return false;
    };
    let (mut min, mut max) = (first, first);
    for point in points {
        min = Point::new(min.x.min(point.x), min.y.min(point.y));
        max = Point::new(max.x.max(point.x), max.y.max(point.y));
    }
    let extent = max - min;
    let steps = extent.x.abs().min(extent.y.abs());
    steps > HIGH_RES_MIN_STEPS || extent.max_abs_component() > HIGH_RES_MIN_LENGTH
}

#[cfg(test)]
mod tests {
    use super::{EdgeLine, Line, Point};

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    fn assert_point_close(actual: Point, expected: Point) {
        assert!(
            actual.distance(expected) < 1e-3,
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn line_through_two_points_contains_both() {
        let (a, b) = (Point::new(1.0, 2.0), Point::new(7.0, -3.0));
        let line = Line::through(a, b).unwrap();
        assert_close(line.distance(a), 0.0);
        assert_close(line.distance(b), 0.0);
        assert_close(line.distance((a + b) / 2.0), 0.0);
    }

    #[test]
    fn no_line_through_coincident_points() {
        let p = Point::new(3.0, 3.0);
        assert_eq!(Line::through(p, p), None);
    }

    #[test]
    fn fit_needs_points_that_spread_out() {
        assert_eq!(Line::fit(&[], Point::new(1.0, 0.0)), None);
        assert_eq!(
            Line::fit(&[Point::new(2.0, 5.0)], Point::new(1.0, 0.0)),
            None
        );
        assert_eq!(
            Line::fit(&[Point::new(2.0, 5.0); 6], Point::new(1.0, 0.0)),
            None
        );
    }

    #[test]
    fn distance_is_measured_perpendicular_to_the_line() {
        let horizontal = Line::through(Point::new(0.0, 4.0), Point::new(10.0, 4.0)).unwrap();
        assert_close(horizontal.distance(Point::new(3.0, 9.0)), 5.0);
        assert_close(horizontal.distance(Point::new(-20.0, 1.0)), 3.0);

        let diagonal = Line::through(Point::new(0.0, 0.0), Point::new(5.0, 5.0)).unwrap();
        assert_close(diagonal.distance(Point::new(0.0, 2.0)), 2.0_f32.sqrt());
    }

    #[test]
    fn signed_distance_is_positive_on_the_inward_side() {
        let points = [
            Point::new(0.0, 1.0),
            Point::new(4.0, 1.0),
            Point::new(8.0, 1.0),
        ];
        let below = Line::fit(&points, Point::new(0.0, 1.0)).unwrap();
        assert_close(below.signed_distance(Point::new(2.0, 4.0)), 3.0);
        assert_close(below.signed_distance(Point::new(2.0, -1.0)), -2.0);

        let above = Line::fit(&points, Point::new(0.0, -1.0)).unwrap();
        assert_close(above.signed_distance(Point::new(2.0, 4.0)), -3.0);
        assert_close(above.signed_distance(Point::new(2.0, -1.0)), 2.0);
    }

    #[test]
    fn fit_handles_vertical_horizontal_and_sloped_lines() {
        type Curve = fn(f32) -> Point;
        let cases: [(&str, Curve); 4] = [
            ("horizontal", |t| Point::new(t, 3.0)),
            ("vertical", |t| Point::new(-2.0, t)),
            ("shallow", |t| Point::new(t, 0.25 * t + 1.0)),
            ("steep", |t| Point::new(0.1 * t + 4.0, t)),
        ];
        for (name, at) in cases {
            let points: Vec<Point> = (0..20_u8).map(|i| at(f32::from(i))).collect();
            let line = Line::fit(&points, Point::default()).unwrap();
            for t in [-10.0, 0.0, 7.5, 40.0] {
                assert!(line.distance(at(t)) < 1e-3, "{name} at {t}");
            }
        }
    }

    #[test]
    fn fit_averages_out_symmetric_noise() {
        // points alternate one pixel above and below y = 10
        let points: Vec<Point> = (0..40_u8)
            .map(|i| Point::new(f32::from(i), if i % 2 == 0 { 9.0 } else { 11.0 }))
            .collect();
        let line = Line::fit(&points, Point::new(0.0, 1.0)).unwrap();
        assert!(line.distance(Point::new(0.0, 10.0)) < 0.1);
        assert!(line.distance(Point::new(39.0, 10.0)) < 0.1);
    }

    #[test]
    fn intersection_of_crossing_lines() {
        let a = Line::through(Point::new(0.0, 0.0), Point::new(10.0, 10.0)).unwrap();
        let b = Line::through(Point::new(0.0, 10.0), Point::new(10.0, 0.0)).unwrap();
        assert_point_close(a.intersection(&b).unwrap(), Point::new(5.0, 5.0));
        assert_point_close(b.intersection(&a).unwrap(), Point::new(5.0, 5.0));

        let vertical = Line::through(Point::new(3.0, -1.0), Point::new(3.0, 8.0)).unwrap();
        let horizontal = Line::through(Point::new(-4.0, 2.0), Point::new(9.0, 2.0)).unwrap();
        assert_point_close(
            vertical.intersection(&horizontal).unwrap(),
            Point::new(3.0, 2.0),
        );
    }

    #[test]
    fn intersection_does_not_depend_on_which_way_the_normals_point() {
        let points_a = [Point::new(0.0, 1.0), Point::new(6.0, 4.0)];
        let points_b = [Point::new(1.0, 9.0), Point::new(5.0, 0.0)];
        let expected = Line::through(points_a[0], points_a[1])
            .unwrap()
            .intersection(&Line::through(points_b[0], points_b[1]).unwrap())
            .unwrap();
        for inward_a in [Point::new(0.0, 1.0), Point::new(0.0, -1.0)] {
            for inward_b in [Point::new(1.0, 0.0), Point::new(-1.0, 0.0)] {
                let a = Line::fit(&points_a, inward_a).unwrap();
                let b = Line::fit(&points_b, inward_b).unwrap();
                assert_point_close(a.intersection(&b).unwrap(), expected);
            }
        }
    }

    #[test]
    fn parallel_lines_do_not_intersect() {
        let a = Line::through(Point::new(0.0, 0.0), Point::new(10.0, 5.0)).unwrap();
        let b = Line::through(Point::new(0.0, 3.0), Point::new(10.0, 8.0)).unwrap();
        assert_eq!(a.intersection(&b), None);
        assert_eq!(a.intersection(&a), None);
    }

    fn row(y: f32, xs: std::ops::Range<u8>) -> Vec<Point> {
        xs.map(|x| Point::new(f32::from(x), y)).collect()
    }

    #[test]
    fn edge_fit_drops_outliers_and_refits() {
        let mut points = row(5.0, 0..30);
        // strays on the outside of the edge, beyond twice the tolerance
        points.push(Point::new(10.0, 0.5));
        points.push(Point::new(20.0, 0.5));
        let inward = Point::new(0.0, 3.0);

        let plain = Line::fit(&points, inward).unwrap();
        assert!(plain.distance(Point::new(15.0, 5.0)) > 0.1);

        let edge = EdgeLine::fit(points, inward, 1.0).unwrap();
        assert_close(edge.line().distance(Point::new(15.0, 5.0)), 0.0);
        assert_close(edge.line().signed_distance(Point::new(15.0, 7.0)), 2.0);
    }

    #[test]
    fn edge_fit_tolerates_twice_the_distance_on_the_outside() {
        let inward = Point::new(0.0, 1.0);
        let fit_with_stray = |stray_y: f32| {
            let mut points = row(5.0, 0..60);
            points.push(Point::new(30.0, stray_y));
            let edge = EdgeLine::fit(points, inward, 1.0).unwrap();
            // true only when the stray sample was dropped
            edge.line().distance(Point::new(30.0, 5.0)) < 1e-4
        };
        assert!(fit_with_stray(6.5), "1.5 px inside is an outlier");
        assert!(!fit_with_stray(3.5), "1.5 px outside is kept");
        assert!(fit_with_stray(2.5), "2.5 px outside is an outlier");
    }

    #[test]
    fn edge_fit_fails_without_a_usable_line() {
        let inward = Point::new(0.0, 1.0);
        assert_eq!(EdgeLine::fit(Vec::new(), inward, 1.0), None);
        assert_eq!(
            EdgeLine::fit(vec![Point::new(1.0, 1.0); 5], inward, 1.0),
            None
        );
    }

    #[test]
    fn edge_fit_fails_when_every_sample_is_an_outlier() {
        // the corners of a square: the best line runs through the middle, far from all four
        let points = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        assert_eq!(EdgeLine::fit(points, Point::new(0.0, 1.0), 1.0), None);
    }

    #[test]
    fn short_axis_aligned_edges_are_low_res() {
        let inward = Point::new(0.0, 1.0);
        let short = EdgeLine::fit(row(5.0, 0..20), inward, 1.0).unwrap();
        assert!(!short.is_high_res());

        let long = EdgeLine::fit(row(5.0, 0..60), inward, 1.0).unwrap();
        assert!(long.is_high_res());

        let sloped: Vec<Point> = (0..20_u8)
            .map(|i| Point::new(f32::from(i), 5.0 + 0.2 * f32::from(i)))
            .collect();
        assert!(EdgeLine::fit(sloped, inward, 1.0).unwrap().is_high_res());
    }
}
