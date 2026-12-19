/// Reads values of arbitrary bit width from a byte slice, most significant bit first.
#[derive(Debug, Clone)]
pub(crate) struct BitSource<'a> {
    bytes: &'a [u8],
    /// Number of bits already consumed.
    position: usize,
}

impl<'a> BitSource<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// The number of bits left to read.
    pub(crate) const fn available(&self) -> usize {
        self.bytes.len() * 8 - self.position
    }

    /// Consumes the next `count` bits and returns them as the low bits of the result, or
    /// returns `None`, consuming nothing, if fewer than `count` bits are left.
    ///
    /// # Panics
    ///
    /// Panics if `count` is above 32.
    pub(crate) fn read(&mut self, count: u32) -> Option<u32> {
        let value = self.peek(count)?;
        self.position += count as usize;
        Some(value)
    }

    /// Like [`read`](Self::read), but leaves the bits in place.
    ///
    /// # Panics
    ///
    /// Panics if `count` is above 32.
    pub(crate) fn peek(&self, count: u32) -> Option<u32> {
        assert!(count <= u32::BITS, "cannot read {count} bits into a u32");
        if count as usize > self.available() {
            return None;
        }

        let mut value = 0_u32;
        let mut position = self.position;
        let mut remaining = count;
        while remaining > 0 {
            // `position % 8` is below 8, so the cast is lossless
            let consumed_in_byte = (position % 8) as u32;
            let take = remaining.min(8 - consumed_in_byte);
            let byte = u32::from(self.bytes[position / 8]);
            let chunk = (byte >> (8 - consumed_in_byte - take)) & ((1 << take) - 1);
            // `take` is 8 at most, and a shift by 8 only happens after a first chunk left
            // `value` with fewer than 32 significant bits
            value = (value << take) | chunk;
            position += take as usize;
            remaining -= take;
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::BitSource;

    #[test]
    fn reads_most_significant_bits_first() {
        let mut bits = BitSource::new(&[0b1011_0010, 0b0100_0001]);
        assert_eq!(bits.read(1), Some(1));
        assert_eq!(bits.read(2), Some(0b01));
        assert_eq!(bits.read(4), Some(0b1001));
        // crosses the byte boundary
        assert_eq!(bits.read(5), Some(0b00100));
        assert_eq!(bits.read(4), Some(0b0001));
        assert_eq!(bits.available(), 0);
    }

    #[test]
    fn reads_values_wider_than_a_byte() {
        let bytes = [0x12, 0x34, 0x56, 0x78, 0x9A];
        assert_eq!(BitSource::new(&bytes).read(32), Some(0x1234_5678));
        assert_eq!(BitSource::new(&bytes).read(16), Some(0x1234));
        assert_eq!(BitSource::new(&bytes).read(13), Some(0x1234 >> 3));

        let mut bits = BitSource::new(&bytes);
        assert_eq!(bits.read(4), Some(0x1));
        assert_eq!(bits.read(32), Some(0x2345_6789));
        assert_eq!(bits.read(4), Some(0xA));
    }

    #[test]
    fn available_counts_down() {
        let mut bits = BitSource::new(&[0xFF; 3]);
        assert_eq!(bits.available(), 24);
        bits.read(5).unwrap();
        assert_eq!(bits.available(), 19);
        bits.read(19).unwrap();
        assert_eq!(bits.available(), 0);
    }

    #[test]
    fn reading_past_the_end_fails_without_consuming() {
        let mut bits = BitSource::new(&[0xA5]);
        assert_eq!(bits.read(9), None);
        assert_eq!(bits.available(), 8);
        assert_eq!(bits.read(8), Some(0xA5));
        assert_eq!(bits.read(1), None);
        assert_eq!(BitSource::new(&[]).read(1), None);
    }

    #[test]
    fn reading_zero_bits_always_succeeds() {
        let mut bits = BitSource::new(&[]);
        assert_eq!(bits.read(0), Some(0));
        assert_eq!(bits.peek(0), Some(0));
    }

    #[test]
    fn peek_does_not_consume() {
        let mut bits = BitSource::new(&[0b1100_0101, 0xFF]);
        bits.read(3).unwrap();
        assert_eq!(bits.peek(7), Some(0b001_0111));
        assert_eq!(bits.available(), 13);
        assert_eq!(bits.read(7), Some(0b001_0111));
        assert_eq!(bits.peek(7), None);
    }

    #[test]
    #[should_panic(expected = "cannot read 33 bits")]
    fn more_than_32_bits_at_once_is_a_bug() {
        let _ = BitSource::new(&[0; 8]).read(33);
    }

    proptest! {
        /// Reading in chunks of any size gives the same bits as reading them one at a time.
        #[test]
        fn chunked_reads_match_single_bit_reads(
            bytes in prop::collection::vec(any::<u8>(), 0..24),
            chunks in prop::collection::vec(0_u32..=32, 0..24),
        ) {
            let mut chunked = BitSource::new(&bytes);
            let mut single = BitSource::new(&bytes);
            for count in chunks {
                let before = chunked.available();
                match chunked.read(count) {
                    Some(value) => {
                        let mut expected = 0_u64;
                        for _ in 0..count {
                            expected = (expected << 1) | u64::from(single.read(1).unwrap());
                        }
                        prop_assert_eq!(u64::from(value), expected);
                        prop_assert_eq!(chunked.available(), before - count as usize);
                    }
                    None => {
                        prop_assert!(count as usize > before);
                        prop_assert_eq!(chunked.available(), before);
                    }
                }
                prop_assert_eq!(chunked.peek(0), Some(0));
            }
        }
    }
}
