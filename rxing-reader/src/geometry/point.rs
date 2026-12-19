use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// A point, or a vector, in image coordinates.
///
/// `x` grows to the right and `y` grows downwards. Pixel `(col, row)` covers the square from
/// `(col, row)` to `(col + 1, row + 1)`, so its centre is at `(col + 0.5, row + 0.5)`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Point {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl Point {
    pub(crate) const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub(crate) fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// The z component of the cross product of the two vectors.
    pub(crate) fn cross(self, other: Self) -> f32 {
        self.x * other.y - other.x * self.y
    }

    /// Euclidean length.
    pub(crate) fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    /// Length under the maximum norm: the larger of `|x|` and `|y|`.
    pub(crate) fn max_abs_component(self) -> f32 {
        self.x.abs().max(self.y.abs())
    }

    pub(crate) fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }

    /// The vector scaled to unit length. The zero vector has no direction and yields NaN.
    pub(crate) fn normalized(self) -> Self {
        self / self.length()
    }

    /// The vector scaled so that its larger component is ±1, which makes repeated steps along
    /// it visit one pixel per step the way Bresenham's line algorithm does. The zero vector is
    /// returned unchanged.
    pub(crate) fn bresenham_direction(self) -> Self {
        let longest = self.max_abs_component();
        if longest == 0.0 { self } else { self / longest }
    }

    /// The vector with its smaller component zeroed, vertical when both are equally large.
    pub(crate) fn main_direction(self) -> Self {
        if self.x.abs() > self.y.abs() {
            Self::new(self.x, 0.0)
        } else {
            Self::new(0.0, self.y)
        }
    }

    pub(crate) fn round(self) -> Self {
        Self::new(self.x.round(), self.y.round())
    }

    pub(crate) fn floor(self) -> Self {
        Self::new(self.x.floor(), self.y.floor())
    }

    /// The centre of the pixel, or module, in column `x` of row `y`.
    pub(crate) fn pixel_center(x: usize, y: usize) -> Self {
        // exact for every index an image or a symbol can have
        Self::new(x as f32 + 0.5, y as f32 + 0.5)
    }

    /// The centre of the pixel that contains this point.
    pub(crate) fn centered(self) -> Self {
        Self::new(self.x.floor() + 0.5, self.y.floor() + 0.5)
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Neg for Point {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

impl AddAssign for Point {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for Point {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl Mul<f32> for Point {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Mul<Point> for f32 {
    type Output = Point;

    fn mul(self, rhs: Point) -> Point {
        rhs * self
    }
}

impl Div<f32> for Point {
    type Output = Self;

    fn div(self, rhs: f32) -> Self {
        Self::new(self.x / rhs, self.y / rhs)
    }
}

impl Sum for Point {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), Add::add)
    }
}

impl<'a> Sum<&'a Point> for Point {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.copied().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::Point;

    #[test]
    fn arithmetic_is_component_wise() {
        let a = Point::new(1.0, -2.0);
        let b = Point::new(0.5, 4.0);
        assert_eq!(a + b, Point::new(1.5, 2.0));
        assert_eq!(a - b, Point::new(0.5, -6.0));
        assert_eq!(-a, Point::new(-1.0, 2.0));
        assert_eq!(a * 2.0, Point::new(2.0, -4.0));
        assert_eq!(2.0 * a, a * 2.0);
        assert_eq!(a / 2.0, Point::new(0.5, -1.0));

        let mut c = a;
        c += b;
        assert_eq!(c, a + b);
        c -= b;
        assert_eq!(c, a);
    }

    #[test]
    fn sum_adds_every_point() {
        let points = [
            Point::new(1.0, 2.0),
            Point::new(3.0, 4.0),
            Point::new(-2.0, -1.0),
        ];
        assert_eq!(points.iter().sum::<Point>(), Point::new(2.0, 5.0));
        assert_eq!(points.into_iter().sum::<Point>(), Point::new(2.0, 5.0));
        assert_eq!(std::iter::empty::<Point>().sum::<Point>(), Point::default());
    }

    #[test]
    fn dot_and_cross_products() {
        let right = Point::new(1.0, 0.0);
        let down = Point::new(0.0, 1.0);
        assert_eq!(right.dot(down), 0.0);
        assert_eq!(right.dot(right), 1.0);
        // y grows downwards, so "down" is clockwise from "right"
        assert_eq!(right.cross(down), 1.0);
        assert_eq!(down.cross(right), -1.0);
        assert_eq!(Point::new(1.0, 2.0).dot(Point::new(3.0, -1.0)), 1.0);
        assert_eq!(Point::new(1.0, 2.0).cross(Point::new(3.0, -1.0)), -7.0);
    }

    #[test]
    fn lengths_and_distances() {
        let v = Point::new(3.0, -4.0);
        assert_eq!(v.length(), 5.0);
        assert_eq!(v.max_abs_component(), 4.0);
        assert_eq!(Point::new(1.0, 1.0).distance(Point::new(4.0, 5.0)), 5.0);
        assert_eq!(v.distance(v), 0.0);
    }

    #[test]
    fn normalized_has_unit_length_and_keeps_direction() {
        let n = Point::new(3.0, 4.0).normalized();
        assert!((n.length() - 1.0).abs() < 1e-6);
        assert!((n.x - 0.6).abs() < 1e-6 && (n.y - 0.8).abs() < 1e-6);
        assert!(Point::default().normalized().x.is_nan());
    }

    #[test]
    fn bresenham_direction_steps_one_pixel_along_the_longer_axis() {
        assert_eq!(
            Point::new(3.0, 1.5).bresenham_direction(),
            Point::new(1.0, 0.5)
        );
        assert_eq!(
            Point::new(-2.0, 8.0).bresenham_direction(),
            Point::new(-0.25, 1.0)
        );
        assert_eq!(
            Point::new(0.0, -5.0).bresenham_direction(),
            Point::new(0.0, -1.0)
        );
        assert_eq!(Point::default().bresenham_direction(), Point::default());
    }

    #[test]
    fn main_direction_keeps_the_larger_component() {
        assert_eq!(Point::new(5.0, 2.0).main_direction(), Point::new(5.0, 0.0));
        assert_eq!(
            Point::new(1.0, -4.0).main_direction(),
            Point::new(0.0, -4.0)
        );
        assert_eq!(Point::new(-3.0, 3.0).main_direction(), Point::new(0.0, 3.0));
    }

    #[test]
    fn rounding_helpers() {
        let v = Point::new(2.3, 3.8);
        assert_eq!(v.round(), Point::new(2.0, 4.0));
        assert_eq!(v.floor(), Point::new(2.0, 3.0));
        assert_eq!(v.centered(), Point::new(2.5, 3.5));

        let negative = Point::new(-0.2, -1.7);
        assert_eq!(negative.floor(), Point::new(-1.0, -2.0));
        assert_eq!(negative.centered(), Point::new(-0.5, -1.5));
        // a pixel centre is a fixed point
        assert_eq!(v.centered().centered(), v.centered());
    }
}
