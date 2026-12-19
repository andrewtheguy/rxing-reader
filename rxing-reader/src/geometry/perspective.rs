use super::{Point, Quadrilateral};

/// Magnitude below which a denominator counts as zero.
const DENOMINATOR_EPSILON: f32 = 1e-6;

/// A projective mapping of the plane: the transform under which a flat surface seen from one
/// viewpoint turns into the same surface seen from another.
///
/// Stored as the 3×3 matrix that acts on homogeneous column vectors `(x, y, 1)`. Derived
/// from section 3.4.2 of George Wolberg's "Digital Image Warping".
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PerspectiveTransform([[f32; 3]; 3]);

impl PerspectiveTransform {
    /// The transform that takes the corners of `from` to the matching corners of `to`.
    ///
    /// Returns `None` unless both quadrilaterals are convex with well separated corners
    /// (see [`Quadrilateral::is_convex`]).
    pub(crate) fn between(from: &Quadrilateral, to: &Quadrilateral) -> Option<Self> {
        if !(from.is_convex() && to.is_convex()) {
            return None;
        }
        let from_to_square = Self::from_unit_square(from)?.adjugate();
        let square_to_to = Self::from_unit_square(to)?;
        Some(square_to_to.after(&from_to_square))
    }

    /// Maps `point`, or returns `None` if it lies on the line that the transform sends to
    /// infinity.
    pub(crate) fn apply(&self, point: Point) -> Option<Point> {
        let [x_row, y_row, w_row] = &self.0;
        let along = |row: &[f32; 3]| row[0] * point.x + row[1] * point.y + row[2];

        let denominator = along(w_row);
        if denominator.abs() < DENOMINATOR_EPSILON {
            return None;
        }
        Some(Point::new(
            along(x_row) / denominator,
            along(y_row) / denominator,
        ))
    }

    /// The transform taking the unit square `(0,0) (1,0) (1,1) (0,1)` to `quad`.
    fn from_unit_square(quad: &Quadrilateral) -> Option<Self> {
        let [p0, p1, p2, p3] = quad.0;

        let d3 = p0 - p1 + p2 - p3;
        if d3 == Point::default() {
            // a parallelogram: the mapping is affine
            return Some(Self([
                [p1.x - p0.x, p2.x - p1.x, p0.x],
                [p1.y - p0.y, p2.y - p1.y, p0.y],
                [0.0, 0.0, 1.0],
            ]));
        }

        let d1 = p1 - p2;
        let d2 = p3 - p2;
        let denominator = d1.cross(d2);
        if denominator.abs() < DENOMINATOR_EPSILON {
            return None;
        }
        let g = d3.cross(d2) / denominator;
        let h = d1.cross(d3) / denominator;
        Some(Self([
            [p1.x - p0.x + g * p1.x, p3.x - p0.x + h * p3.x, p0.x],
            [p1.y - p0.y + g * p1.y, p3.y - p0.y + h * p3.y, p0.y],
            [g, h, 1.0],
        ]))
    }

    /// The transpose of the cofactor matrix. It is the inverse up to a scale factor, and
    /// scaling a projective matrix does not change the mapping, so it serves as the inverse.
    fn adjugate(&self) -> Self {
        let [[a, b, c], [d, e, f], [g, h, i]] = self.0;
        Self([
            [e * i - h * f, h * c - b * i, b * f - e * c],
            [g * f - d * i, a * i - g * c, d * c - a * f],
            [d * h - g * e, g * b - a * h, a * e - d * b],
        ])
    }

    /// The transform that applies `first` and then `self`.
    fn after(&self, first: &Self) -> Self {
        let (m, n) = (&self.0, &first.0);
        Self(std::array::from_fn(|row| {
            std::array::from_fn(|col| {
                m[row][0] * n[0][col] + m[row][1] * n[1][col] + m[row][2] * n[2][col]
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{PerspectiveTransform, Point, Quadrilateral};

    fn quad(corners: [(f32, f32); 4]) -> Quadrilateral {
        Quadrilateral(corners.map(|(x, y)| Point::new(x, y)))
    }

    fn assert_close(actual: Point, expected: Point, tolerance: f32) {
        assert!(
            actual.distance(expected) < tolerance,
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn corners_map_to_corners() {
        let from = Quadrilateral::rectangle(3.5, 3.5, 17.5, 17.5);
        let to = quad([(102.0, 54.0), (310.0, 80.0), (290.0, 300.0), (90.0, 260.0)]);
        let transform = PerspectiveTransform::between(&from, &to).unwrap();
        for i in 0..4 {
            assert_close(transform.apply(from[i]).unwrap(), to[i], 1e-2);
        }
    }

    #[test]
    fn translation_and_scale_between_rectangles() {
        let from = Quadrilateral::rectangle(0.0, 0.0, 10.0, 10.0);
        let to = Quadrilateral::rectangle(100.0, 50.0, 130.0, 70.0);
        let transform = PerspectiveTransform::between(&from, &to).unwrap();
        assert_close(
            transform.apply(Point::new(5.0, 5.0)).unwrap(),
            Point::new(115.0, 60.0),
            1e-3,
        );
        assert_close(
            transform.apply(Point::new(-10.0, 20.0)).unwrap(),
            Point::new(70.0, 90.0),
            1e-3,
        );
    }

    #[test]
    fn straight_lines_stay_straight() {
        let from = Quadrilateral::rectangle(0.0, 0.0, 20.0, 20.0);
        let to = quad([(10.0, 10.0), (200.0, 40.0), (170.0, 220.0), (30.0, 180.0)]);
        let transform = PerspectiveTransform::between(&from, &to).unwrap();

        let image_of = |t: f32| transform.apply(Point::new(t, 0.5 * t + 3.0)).unwrap();
        let (start, end) = (image_of(0.0), image_of(20.0));
        for t in [2.0, 7.0, 11.5, 18.0] {
            let p = image_of(t);
            let off_line = (end - start).cross(p - start) / (end - start).length();
            assert!(off_line.abs() < 1e-2, "t = {t}: {off_line} px off the line");
        }
    }

    #[test]
    fn rejects_quadrilaterals_that_are_not_convex() {
        let square = Quadrilateral::rectangle(0.0, 0.0, 10.0, 10.0);
        let bow_tie = quad([(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]);
        let flat = quad([(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)]);
        assert_eq!(PerspectiveTransform::between(&square, &bow_tie), None);
        assert_eq!(PerspectiveTransform::between(&bow_tie, &square), None);
        assert_eq!(PerspectiveTransform::between(&square, &flat), None);
        assert_eq!(
            PerspectiveTransform::between(&square, &Quadrilateral::default()),
            None
        );
    }

    #[test]
    fn points_on_the_vanishing_line_have_no_image() {
        // A trapezoid whose slanted sides meet at (5, 20); the transform back to a square
        // sends that point, and the whole horizontal line through it, to infinity.
        let trapezoid = quad([(0.0, 0.0), (10.0, 0.0), (7.5, 10.0), (2.5, 10.0)]);
        let square = Quadrilateral::rectangle(0.0, 0.0, 10.0, 10.0);
        let transform = PerspectiveTransform::between(&trapezoid, &square).unwrap();
        assert_eq!(transform.apply(Point::new(5.0, 20.0)), None);
        assert_eq!(transform.apply(Point::new(-30.0, 20.0)), None);
        assert!(transform.apply(Point::new(5.0, 5.0)).is_some());
    }

    /// A convex quadrilateral: a square with every corner moved by less than a tenth of its
    /// side.
    fn nearly_square() -> impl Strategy<Value = Quadrilateral> {
        let jitter = || (-9.0_f32..9.0, -9.0_f32..9.0);
        (
            10.0_f32..500.0,
            10.0_f32..500.0,
            [jitter(), jitter(), jitter(), jitter()],
        )
            .prop_map(|(left, top, jitter)| {
                let mut quad = Quadrilateral::rectangle(left, top, left + 100.0, top + 100.0);
                for (corner, (dx, dy)) in quad.0.iter_mut().zip(jitter) {
                    *corner += Point::new(dx, dy);
                }
                quad
            })
    }

    proptest! {
        #[test]
        fn mapping_there_and_back_returns_to_the_start(
            from in nearly_square(),
            to in nearly_square(),
            u in 0.0_f32..1.0,
            v in 0.0_f32..1.0,
        ) {
            let forward = PerspectiveTransform::between(&from, &to).unwrap();
            let backward = PerspectiveTransform::between(&to, &from).unwrap();

            // a point inside `from`, by bilinear interpolation of its corners
            let top = from[0] + (from[1] - from[0]) * u;
            let bottom = from[3] + (from[2] - from[3]) * u;
            let start = top + (bottom - top) * v;

            let there = forward.apply(start).unwrap();
            let back = backward.apply(there).unwrap();
            prop_assert!(back.distance(start) < 0.05, "{start:?} -> {there:?} -> {back:?}");
        }

        #[test]
        fn corners_always_map_to_corners(from in nearly_square(), to in nearly_square()) {
            let transform = PerspectiveTransform::between(&from, &to).unwrap();
            for i in 0..4 {
                let image = transform.apply(from[i]).unwrap();
                prop_assert!(image.distance(to[i]) < 0.05, "corner {i}: {image:?} vs {:?}", to[i]);
            }
        }
    }
}
