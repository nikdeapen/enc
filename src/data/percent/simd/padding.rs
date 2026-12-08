use crate::data::util::copy_short;
use core::mem::MaybeUninit;

/// The pad byte past the end of the data.
///
/// # Note
/// - It's never encoded with any config, so each one is encoded as one char after the data's chars.
/// - It's valid, & it's no hex char, so it ends no escape & each one is decoded as one byte after the data's bytes.
pub(crate) const PAD: u8 = b'z';

/// Copies the `data` into an array of `N` bytes, with the `PAD` byte past its end.
///
/// # Note
/// - The `data` must have at most `N` bytes, & at most 64.
#[inline(always)]
pub(crate) fn padded<const N: usize>(data: &[u8]) -> [u8; N] {
    let mut padded: [u8; N] = [PAD; N];
    copy_short(data, &mut padded[..data.len()]);
    padded
}

/// Gets the length of the padded blocks of the tail of the `data` from the `start`, with the 2 chars after them.
#[inline(always)]
pub(crate) fn tail_len(data: &[u8], start: usize) -> usize {
    (data.len() - start).next_multiple_of(16) + 2
}

/// Copies the `data` into the `target`, which must have the same length of at most 64 bytes.
#[inline(always)]
pub(crate) fn copy_data(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: A `MaybeUninit<u8>` has the layout of a `u8`, & the bytes can't be written through a shared slice.
    let data: &[MaybeUninit<u8>] = unsafe { &*(data as *const [u8] as *const [MaybeUninit<u8>]) };
    copy_short(data, target);
}

#[cfg(test)]
mod tests {
    use crate::data::percent::simd::padding::{PAD, copy_data, padded, tail_len};
    use core::mem::MaybeUninit;

    #[test]
    fn fn_padded() {
        assert_eq!(padded::<4>(b""), [PAD; 4]);
        assert_eq!(padded::<4>(b"ab"), [b'a', b'b', PAD, PAD]);
        assert_eq!(padded::<4>(b"abcd"), *b"abcd");
    }

    #[test]
    fn fn_tail_len() {
        let test_cases: &[(usize, usize, usize)] = &[
            // (data length, start, tail length)
            (0, 0, 2),
            (1, 0, 18),
            (16, 0, 18),
            (17, 0, 34),
            (40, 32, 18),
        ];
        for (len, start, expected) in test_cases {
            let data: Vec<u8> = vec![0; *len];
            assert_eq!(
                tail_len(&data, *start),
                *expected,
                "len={len} start={start}"
            );
        }
    }

    #[test]
    fn fn_copy_data() {
        for len in 0..=64 {
            let data: Vec<u8> = (0..len as u8).collect();
            let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); len];
            copy_data(&data, &mut target);
            // SAFETY: Every byte of the target was initialized.
            let copied: Vec<u8> = target.iter().map(|b| unsafe { b.assume_init() }).collect();
            assert_eq!(copied, data, "len={len}");
        }
    }
}
