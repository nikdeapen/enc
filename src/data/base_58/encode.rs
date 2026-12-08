/// Gets an upper bound of the number of digits of `len` bytes, or `usize::MAX` if it overflows.
///
/// # Note
/// - A byte holds `log58(256) = 1.3657` digits, so `1.37` digits per byte is less than 1% more.
#[inline(always)]
pub(crate) const fn max_digits(len: usize) -> usize {
    match len.checked_mul(137) {
        Some(len) => len.div_ceil(100),
        None => usize::MAX,
    }
}

#[cfg(test)]
mod tests {
    use crate::data::base_58::encode::max_digits;

    #[test]
    fn fn_max_digits() {
        // A byte holds `log58(256)` digits, so `n` bytes hold at most `ceil(n * log58(256))` digits.
        for len in 0..=10_000 {
            let digits: usize = (len as f64 * 256f64.log(58.0)).ceil() as usize;
            assert!(max_digits(len) >= digits, "len={len}");
        }
        assert_eq!(max_digits(usize::MAX), usize::MAX);
    }
}
