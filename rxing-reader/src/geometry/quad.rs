use std::ops::{Index, IndexMut};

use super::Point;

/// Ratio between the largest and the smallest corner cross product above which a convex
/// quadrilateral is still rejected, see [`Quadrilateral::is_convex`].
const MAX_CORNER_CROSS_RATIO: f32 = 4.0;

/// Four corners, in order around the outline. By convention the first corner is the top-left
/// one and the others follow clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Quadrilateral(pub(crate) [Point; 4]);

impl Quadrilateral {
    /// An axis-aligned rectangle with its top-left corner at `(left, top)`.
    pub(crate) fn rectangle(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self([
            Point::new(left, top),
            Point::new(right, top),
            Point::new(right, bottom),
            Point::new(left, bottom),
        ])
    }

    /// Whether the outline is convex and none of its corners is close to lying on a line with
    /// its neighbours.
    ///
    /// Convexity alone does not make a quadrilateral safe to build a perspective transform
    /// from: when one corner is almost in line with two others, the corners can project inside
    /// an image while points near them project outside. The ratio between the largest and the
    /// smallest corner cross product measures that; it stays below 2 for undistorted symbols,
    /// reaches about 3 for strongly skewed ones, and 14 has been seen to trigger the problem.
    pub(crate) fn is_convex(&self) -> bool {
        let corners = &self.0;
        let mut smallest = f32::INFINITY;
        let mut largest = 0.0_f32;
        let mut turns_clockwise = None;

        for i in 0..4 {
            let corner = corners[(i + 1) % 4];
            let cross = (corners[(i + 2) % 4] - corner).cross(corners[i] - corner);
            smallest = smallest.min(cross.abs());
            largest = largest.max(cross.abs());

            let clockwise = cross > 0.0;
            if *turns_clockwise.get_or_insert(clockwise) != clockwise {
                return false;
            }
        }

        smallest.is_finite()
            && smallest > f32::EPSILON
            && largest / smallest < MAX_CORNER_CROSS_RATIO
    }

    /// The quadrilateral halfway between `a` and `b`.
    ///
    /// The two may list their corners starting from different ones, so `b` is first rotated
    /// to start at its corner nearest to the first corner of `a`.
    pub(crate) fn blend(a: &Self, b: &Self) -> Self {
        let distance = |i: &usize| b[*i].distance(a[0]);
        let offset = (0..4)
            .rev()
            .min_by(|i, j| distance(i).total_cmp(&distance(j)))
            .unwrap_or(0);

        Self(std::array::from_fn(|i| (a[i] + b[(i + offset) % 4]) / 2.0))
    }
}

impl Index<usize> for Quadrilateral {
    type Output = Point;

    fn index(&self, index: usize) -> &Point {
        &self.0[index]
    }
}

impl IndexMut<usize> for Quadrilateral {
    fn index_mut(&mut self, index: usize) -> &mut Point {
        &mut self.0[index]
    }
}

#[cfg(test)]
mod tests {
    use super::{Point, Quadrilateral};

    fn quad(corners: [(f32, f32); 4]) -> Quadrilateral {
        Quadrilateral(corners.map(|(x, y)| Point::new(x, y)))
    }

    #[test]
    fn rectangle_lists_corners_clockwise_from_top_left() {
        assert_eq!(
            Quadrilateral::rectangle(1.0, 2.0, 5.0, 8.0),
            quad([(1.0, 2.0), (5.0, 2.0), (5.0, 8.0), (1.0, 8.0)])
        );
    }

    #[test]
    fn rectangles_are_convex_in_either_winding() {
        let clockwise = Quadrilateral::rectangle(0.0, 0.0, 10.0, 6.0);
        assert!(clockwise.is_convex());

        let mut counter_clockwise = clockwise;
        counter_clockwise.0.reverse();
        assert!(counter_clockwise.is_convex());
    }

    #[test]
    fn moderately_skewed_quadrilateral_is_convex() {
        assert!(quad([(0.0, 0.0), (10.0, 1.0), (12.0, 9.0), (-1.0, 11.0)]).is_convex());
    }

    #[test]
    fn concave_and_self_intersecting_outlines_are_rejected() {
        // third corner pushed inside
        assert!(!quad([(0.0, 0.0), (10.0, 0.0), (2.0, 2.0), (0.0, 10.0)]).is_convex());
        // bow tie
        assert!(!quad([(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]).is_convex());
    }

    #[test]
    fn degenerate_outlines_are_rejected() {
        // all corners on one line
        assert!(!quad([(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)]).is_convex());
        // two corners coincide
        assert!(!quad([(0.0, 0.0), (0.0, 0.0), (5.0, 5.0), (0.0, 5.0)]).is_convex());
        assert!(!Quadrilateral::default().is_convex());
        assert!(!quad([(0.0, 0.0), (f32::NAN, 0.0), (5.0, 5.0), (0.0, 5.0)]).is_convex());
    }

    #[test]
    fn corner_nearly_in_line_with_its_neighbours_is_rejected() {
        // convex, but the second corner is almost on the line from the first to the third
        let nearly_triangle = quad([(0.0, 0.0), (5.0, 4.5), (10.0, 10.0), (0.0, 10.0)]);
        assert!(!nearly_triangle.is_convex());
    }

    #[test]
    fn blend_averages_matching_corners() {
        let inner = Quadrilateral::rectangle(2.0, 2.0, 8.0, 8.0);
        let outer = Quadrilateral::rectangle(0.0, 0.0, 10.0, 10.0);
        assert_eq!(
            Quadrilateral::blend(&inner, &outer),
            Quadrilateral::rectangle(1.0, 1.0, 9.0, 9.0)
        );
    }

    #[test]
    fn blend_aligns_quadrilaterals_that_start_at_different_corners() {
        let inner = Quadrilateral::rectangle(2.0, 2.0, 8.0, 8.0);
        let outer = Quadrilateral::rectangle(0.0, 0.0, 10.0, 10.0);
        for rotation in 0..4 {
            let mut rotated = outer;
            rotated.0.rotate_left(rotation);
            assert_eq!(
                Quadrilateral::blend(&inner, &rotated),
                Quadrilateral::rectangle(1.0, 1.0, 9.0, 9.0),
                "outer rotated by {rotation}"
            );
        }
    }

    #[test]
    fn corners_can_be_read_and_changed_by_index() {
        let mut q = Quadrilateral::rectangle(0.0, 0.0, 4.0, 4.0);
        assert_eq!(q[2], Point::new(4.0, 4.0));
        q[2] -= Point::new(1.0, 1.0);
        assert_eq!(q[2], Point::new(3.0, 3.0));
    }
}
