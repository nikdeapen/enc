/// Gets the `len` times the `numerator` over the `denominator`, rounded up.
///
/// Returns `usize::MAX` if it overflows.
///
/// # Note
/// - The `len` is split by the `denominator` first, so only a result past `usize::MAX` overflows.
#[inline(always)]
pub(crate) const fn scaled_len(len: usize, numerator: usize, denominator: usize) -> usize {
    debug_assert!(numerator > 0 && denominator > 0);

    let rest: usize =
        ((len % denominator) as u64 * numerator as u64).div_ceil(denominator as u64) as usize;
    match (len / denominator).checked_mul(numerator) {
        Some(whole) => whole.saturating_add(rest),
        None => usize::MAX,
    }
}

#[cfg(test)]
mod tests {
    use crate::util::radix::scaled_len;

    #[test]
    fn fn_scaled_len() {
        let lens: [usize; 9] = [
            0,
            1,
            999,
            1000,
            1001,
            5_900_000,
            u32::MAX as usize,
            usize::MAX / 2,
            usize::MAX,
        ];
        for len in lens {
            for (numerator, denominator) in [(733, 1000), (137, 100), (1, 1)] {
                let exact: u128 = (len as u128 * numerator as u128).div_ceil(denominator as u128);
                let expected: usize = usize::try_from(exact).unwrap_or(usize::MAX);
                assert_eq!(
                    scaled_len(len, numerator, denominator),
                    expected,
                    "len={len} numerator={numerator} denominator={denominator}"
                );
            }
        }
    }

    #[test]
    fn is_the_max_if_only_the_rest_overflows() {
        // The whole part is at most the max, but not with the rest of 99 added.
        let len: usize = usize::MAX / 155 * 100 + 99;
        assert_eq!(scaled_len(len, 155, 100), usize::MAX);
    }
}
