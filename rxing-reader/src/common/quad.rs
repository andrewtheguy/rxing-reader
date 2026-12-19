use crate::{Error, Point, point};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Quadrilateral(pub [Point; 4]);

impl Quadrilateral {}

impl Quadrilateral {
    pub(crate) fn rectangle(width: i32, height: i32, margin: Option<f32>) -> Quadrilateral {
        let margin = margin.unwrap_or(0.0);

        Quadrilateral([
            Point {
                x: margin,
                y: margin,
            },
            Point {
                x: width as f32 - margin,
                y: margin,
            },
            Point {
                x: width as f32 - margin,
                y: height as f32 - margin,
            },
            Point {
                x: margin,
                y: height as f32 - margin,
            },
        ])
    }

    pub(crate) fn rectangle_from_xy(x0: f32, x1: f32, y0: f32, y1: f32, o: Option<f32>) -> Self {
        let o = o.unwrap_or(0.5);
        Quadrilateral::from([
            point(x0 + o, y0 + o),
            point(x1 + o, y0 + o),
            point(x1 + o, y1 + o),
            point(x0 + o, y1 + o),
        ])
    }

    pub(crate) fn is_convex(&self) -> bool {
        let n = self.0.len();
        let mut sign = false;

        let mut m = f32::INFINITY;
        let mut max_cross = 0.0_f32;

        for i in 0..n {
            let d1 = self.0[(i + 2) % n] - self.0[(i + 1) % n];
            let d2 = self.0[i] - self.0[(i + 1) % n];
            let cp = d1.cross(d2);

            m = f32::min(m, cp.abs());
            max_cross = f32::max(max_cross, cp.abs());

            if i == 0 {
                sign = cp > 0.0;
            } else if sign != (cp > 0.0) {
                return false;
            }
        }

        // It turns out being convex is not enough to prevent a "numerical instability"
        // that can cause the corners being projected inside the image boundaries but
        // some points near the corners being projected outside. This has been observed
        // where one corner is almost in line with two others. The M/m ratio is below 2
        // for the complete existing sample set. For very skewed QR codes a value of
        // around 3 is realistic. A value of 14 has been observed to trigger the
        // instability.
        if !m.is_finite() || m <= f32::EPSILON {
            return false;
        }

        max_cross / m < 4.0
    }

    pub(crate) fn blend(a: &Quadrilateral, b: &Quadrilateral) -> Self {
        let c = a[0];
        let dist2_first = |a, b| Point::distance(a, c) < Point::distance(b, c);
        // rotate points such that the the two top_left points are closest to each other
        let min_element =
            b.0.iter()
                .copied()
                .min_by(|a, b| match dist2_first(*a, *b) {
                    true => std::cmp::Ordering::Less,
                    false => std::cmp::Ordering::Greater,
                })
                .unwrap_or_default();
        let offset =
            b.0.iter()
                .position(|v| *v == min_element)
                .unwrap_or_default();

        let mut res = Quadrilateral::default();
        for i in 0..4 {
            res[i] = (a[i] + b[(i + offset) % 4]) / 2.0;
        }

        res
    }
}

impl Default for Quadrilateral {
    fn default() -> Self {
        Self([Point { x: 0.0, y: 0.0 }; 4])
    }
}

impl std::ops::Index<usize> for Quadrilateral {
    type Output = Point;

    fn index(&self, index: usize) -> &Self::Output {
        &self.0[index]
    }
}

impl std::ops::IndexMut<usize> for Quadrilateral {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.0[index]
    }
}

impl From<[Point; 4]> for Quadrilateral {
    fn from(value: [Point; 4]) -> Self {
        Self(value)
    }
}

impl TryFrom<&[Point]> for Quadrilateral {
    type Error = anyhow::Error;

    fn try_from(value: &[Point]) -> Result<Self, Self::Error> {
        anyhow::ensure!(
            value.len() == 4,
            Error::invalid_argument(format!(
                "quadrilateral requires exactly 4 points, got {}",
                value.len()
            ))
        );
        Ok(Self([value[0], value[1], value[2], value[3]]))
    }
}
