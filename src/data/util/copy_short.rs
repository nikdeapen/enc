/// Copies the `source` into the `target`, for slices of at most 64 elements.
///
/// # Note
/// - The copy is made of fixed-size copies that overlap, since a copy of a variable size calls `memcpy`.
/// - The `source` & the `target` must have the same length.
#[inline(always)]
pub(crate) fn copy_short<T: Copy>(source: &[T], target: &mut [T]) {
    debug_assert_eq!(source.len(), target.len());
    debug_assert!(source.len() <= 64);

    match source.len() {
        32.. => copy_overlapping::<T, 32>(source, target),
        16..=31 => copy_overlapping::<T, 16>(source, target),
        8..=15 => copy_overlapping::<T, 8>(source, target),
        4..=7 => copy_overlapping::<T, 4>(source, target),
        2..=3 => copy_overlapping::<T, 2>(source, target),
        1 => target[0] = source[0],
        _ => {}
    }
}

/// Copies the first & last `N` elements of the `source` into the `target`, which covers `N` to `2 * N` elements.
#[inline(always)]
fn copy_overlapping<T: Copy, const N: usize>(source: &[T], target: &mut [T]) {
    let len: usize = source.len();
    target[..N].copy_from_slice(&source[..N]);
    target[len - N..].copy_from_slice(&source[len - N..]);
}

#[cfg(test)]
mod tests {
    use crate::data::util::copy_short::copy_short;

    #[test]
    fn fn_copy_short() {
        let source: Vec<u8> = (1..=64).collect();
        for len in 0..=64 {
            let mut target: [u8; 65] = [0; 65];
            copy_short(&source[..len], &mut target[..len]);
            assert_eq!(&target[..len], &source[..len], "len={len}");
            assert_eq!(target[len], 0, "len={len}");
        }
    }
}
