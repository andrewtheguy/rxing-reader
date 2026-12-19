use crate::{Point, point};
use anyhow::Result;

/// Minimum determinant magnitude for [`intersect`] to treat two lines as
/// non-parallel. Line coefficients are normalized by `RegressionLine::evaluate`
/// so the determinant is unitless, but f32 round-off at pixel scale makes
/// `f32::EPSILON` too tight in practice — `1e-6` rejects near-parallel pairs
/// without false negatives on well-conditioned lines.
pub(crate) const LINE_INTERSECTION_EPS: f32 = 1e-6;

/// Returns the intersection point of two regression lines, or `None` if either
/// line is invalid or the pair is (near-)parallel.
pub(crate) fn intersect<T: RegressionLineTrait + ?Sized, T2: RegressionLineTrait + ?Sized>(
    l1: &T,
    l2: &T2,
) -> Option<Point> {
    if !(l1.is_valid() && l2.is_valid()) {
        return None;
    }

    let d = l1.a() * l2.b() - l1.b() * l2.a();
    if d.abs() < LINE_INTERSECTION_EPS {
        return None;
    }
    let x = (l1.c() * l2.b() - l1.b() * l2.c()) / d;
    let y = (l1.a() * l2.c() - l1.c() * l2.a()) / d;

    Some(point(x, y))
}

pub(crate) trait RegressionLineTrait {
    fn evaluate(&mut self, points: &[Point]) -> bool;
    fn evaluate_self(&mut self) -> bool;

    fn is_valid(&self) -> bool;
    fn normal(&self) -> Point;
    fn signed_distance(&self, p: Point) -> f32;
    fn distance_single(&self, p: Point) -> f32;

    fn add(&mut self, p: Point) -> Result<()>;

    fn set_direction_inward(&mut self, d: Point);

    fn evaluate_max_distance_with(&mut self, max_signed_dist: f64, update_points: bool) -> bool;

    fn is_high_res(&self) -> bool;
    fn a(&self) -> f32;
    fn b(&self) -> f32;
    fn c(&self) -> f32;
}
