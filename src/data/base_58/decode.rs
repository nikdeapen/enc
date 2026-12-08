/// Gets an upper bound of the number of bytes of `len` digits, or `usize::MAX` if it overflows.
///
/// # Note
/// - A digit holds `log256(58) = 0.7322` bytes, so `0.733` bytes per digit is less than 1% more.
#[inline(always)]
pub(crate) const fn max_bytes(len: usize) -> usize {
    match len.checked_mul(733) {
        Some(len) => len.div_ceil(1000),
        None => usize::MAX,
    }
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
        assert_eq!(max_bytes(usize::MAX), usize::MAX);
    }
}
