use anyhow::{Result, bail};

use crate::Error;

use super::Direction;

#[inline(always)]
pub(crate) fn opposite(dir: Direction) -> Direction {
    match dir {
        Direction::Left => Direction::Right,
        Direction::Right => Direction::Left,
    }
}

#[inline(always)]
pub(crate) fn update_min_max<T: Ord + Copy>(min: &mut T, max: &mut T, val: T) {
    *min = std::cmp::min(*min, val);
    *max = std::cmp::max(*max, val);
}

#[inline(always)]
pub(crate) fn update_min_max_float(min: &mut f64, max: &mut f64, val: f64) {
    *min = f64::min(*min, val);
    *max = f64::max(*max, val);
}

pub(crate) fn to_fixed_len_string<T: Into<usize>>(val: T, len: usize) -> Result<String> {
    let original_val: usize = val.into();
    let mut val = original_val;
    let mut result = vec!['0'; len];
    let mut idx = len;
    while idx > 0 && val != 0 {
        idx -= 1;
        result[idx] = char::from(b'0' + (val % 10) as u8);
        val /= 10;
    }
    if val != 0 {
        let actual_len = original_val.to_string().len();
        bail!(Error::invalid_format(format!(
            "Value too large for fixed-length string: length {actual_len} exceeds maximum {len}"
        )));
    }

    Ok(result.iter().collect())
}

pub(crate) fn append_bit<T>(val: &mut T, bit: bool)
where
    T: std::ops::ShlAssign<u32> + std::ops::BitOrAssign + From<bool>,
{
    *val <<= 1;
    *val |= T::from(bit);
}
