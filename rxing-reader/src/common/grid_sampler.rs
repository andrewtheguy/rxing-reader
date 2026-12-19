use anyhow::Result;

use crate::Point;

use super::{BitMatrix, PerspectiveTransform};

pub(crate) trait GridSampler {
    fn sample_grid(
        &self,
        image: &BitMatrix,
        dimension_x: usize,
        dimension_y: usize,
        controls: &[SamplerControl],
    ) -> Result<BitMatrix>;
}

pub(crate) struct SamplerControl {
    pub(crate) p0: Point,
    pub(crate) p1: Point,
    pub(crate) transform: PerspectiveTransform,
}
