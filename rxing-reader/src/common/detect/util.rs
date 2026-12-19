use anyhow::{Result, bail};

use crate::Error;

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
