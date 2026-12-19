//! Bit-level containers: the black-and-white module grid and a reader for packed bit streams.

mod bit_matrix;
mod bit_source;

pub(crate) use bit_matrix::BitMatrix;
pub(crate) use bit_source::BitSource;
