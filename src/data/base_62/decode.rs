use crate::data::util::scaled_len;

/// Gets an upper bound of the number of bytes of `len` digits.
///
/// # Note
/// - A digit holds `log256(62) = 0.7443` bytes, so `0.745` bytes per digit is less than 1% more.
#[inline(always)]
pub(crate) const fn max_bytes(len: usize) -> usize {
    scaled_len(len, 745, 1000)
}

#[cfg(test)]
mod tests {
    use crate::data::base_62::decode::max_bytes;

    #[test]
    fn fn_max_bytes() {
        // A digit holds `log256(62)` bytes, so `n` digits hold at most `ceil(n * log256(62))` bytes.
        for len in 0..=10_000 {
            let bytes: usize = (len as f64 * 62f64.log(256.0)).ceil() as usize;
            assert!(max_bytes(len) >= bytes, "len={len}");
        }
        for len in [5_900_000, u32::MAX as usize, usize::MAX] {
            let exact: u128 = (len as u128 * 745).div_ceil(1000);
            assert_eq!(max_bytes(len) as u128, exact, "len={len}");
        }
    }
}
