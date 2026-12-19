//! Turning a greyscale image into a black-and-white one.

mod global_histogram;
mod hybrid;
mod morphology;

pub(crate) use global_histogram::global_histogram;
pub(crate) use hybrid::hybrid;
pub(crate) use morphology::close;
