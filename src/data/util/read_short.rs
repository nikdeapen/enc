/// Reads the `data`, at most 16 bytes, as a little-endian `u128` with zeros past the `data`.
///
/// # Note
/// - The read is made of fixed-size reads that overlap, since a vector load of bytes just written to memory stalls.
#[inline(always)]
pub(crate) fn read_short(data: &[u8]) -> u128 {
    debug_assert!(data.len() <= 16);

    match data.len() {
        8.. => read_overlapping::<8>(data, |bytes| u64::from_le_bytes(bytes) as u128),
        4..=7 => read_overlapping::<4>(data, |bytes| u32::from_le_bytes(bytes) as u128),
        2..=3 => read_overlapping::<2>(data, |bytes| u16::from_le_bytes(bytes) as u128),
        1 => data[0] as u128,
        _ => 0,
    }
}

/// Reads the first & last `N` bytes of the `data` with the `read` fn, which covers `N` to `2 * N` bytes.
#[inline(always)]
fn read_overlapping<const N: usize>(data: &[u8], read: fn([u8; N]) -> u128) -> u128 {
    let len: usize = data.len();
    let mut first: [u8; N] = [0; N];
    first.copy_from_slice(&data[..N]);
    let mut last: [u8; N] = [0; N];
    last.copy_from_slice(&data[len - N..]);
    // The bytes the first & last reads share are the same, so the bits can be combined with an `or`.
    read(first) | (read(last) << ((len - N) * 8))
}

#[cfg(test)]
mod tests {
    use crate::data::util::read_short::read_short;

    #[test]
    fn fn_read_short() {
        let data: Vec<u8> = (1..=16).collect();
        for len in 0..=16 {
            let mut expected: [u8; 16] = [0; 16];
            expected[..len].copy_from_slice(&data[..len]);
            let expected: u128 = u128::from_le_bytes(expected);
            assert_eq!(read_short(&data[..len]), expected, "len={len}");
        }
    }
}
