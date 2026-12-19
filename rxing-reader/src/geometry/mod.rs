//! Plane geometry used to locate and sample a symbol: points, lines, quadrilaterals and
//! perspective transforms.

mod line;
mod perspective;
mod point;
mod quad;

pub(crate) use line::{EdgeLine, Line};
pub(crate) use perspective::PerspectiveTransform;
pub(crate) use point::Point;
pub(crate) use quad::Quadrilateral;
