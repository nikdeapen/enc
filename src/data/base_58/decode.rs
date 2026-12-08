use crate::data::util::scaled_len;

/// Gets an upper bound of the number of bytes of `len` digits.
///
/// # Note
/// - A digit holds `log256(58) = 0.7322` bytes, so `0.733` bytes per digit is less than 1% more.
#[inline(always)]
pub(crate) const fn max_bytes(len: usize) -> usize {
    scaled_len(len, 733, 1000)
}

#[cfg(test)]
mod tests {
    use crate::data::base_58::decode::max_bytes;

    #[test]
    fn fn_max_bytes() {
        // A digit holds `log256(58)` bytes, so `n` digits hold at most `ceil(n * log256(58))` bytes.
        for len in 0..=10_000 {
            let bytes: usize = (len as f64 * 58f64.log(256.0)).ceil() as usize;
            assert!(max_bytes(len) >= bytes, "len={len}");
        }
        for len in [5_900_000, u32::MAX as usize, usize::MAX] {
            let exact: u128 = (len as u128 * 733).div_ceil(1000);
            assert_eq!(max_bytes(len) as u128, exact, "len={len}");
        }
    }
}
