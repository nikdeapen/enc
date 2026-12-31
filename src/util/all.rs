/// Checks if every byte of the data passes a check.
///
/// # Note
/// - The bytes are checked in fixed-size blocks without an early exit inside a block. This lets the
///   checks vectorize.
/// - The tail is checked in overlapping blocks. Some of its bytes are checked twice.
#[inline(always)]
pub(crate) fn all<F>(data: &[u8], check: F) -> bool
where
    F: Fn(u8) -> bool + Copy,
{
    let (blocks, rest): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    if !blocks
        .iter()
        .all(|block: &[u8; 64]| all_block(block, check))
    {
        return false;
    }
    let (blocks, rest): (&[[u8; 16]], &[u8]) = rest.as_chunks::<16>();
    blocks
        .iter()
        .all(|block: &[u8; 16]| all_block(block, check))
        && all_short(rest, check)
}

/// Checks if every byte of short data passes a check.
///
/// # Note
/// - The `data` must have fewer than 16 bytes.
/// - Two overlapping blocks cover 4 to 15 bytes.
/// - The first, middle and last bytes cover 1 to 3 bytes.
#[inline(always)]
fn all_short<F>(data: &[u8], check: F) -> bool
where
    F: Fn(u8) -> bool + Copy,
{
    debug_assert!(data.len() < 16);

    if let (Some(first), Some(last)) = (data.first_chunk::<8>(), data.last_chunk::<8>()) {
        all_block(first, check) & all_block(last, check)
    } else if let (Some(first), Some(last)) = (data.first_chunk::<4>(), data.last_chunk::<4>()) {
        all_block(first, check) & all_block(last, check)
    } else if let (Some(first), Some(last)) = (data.first(), data.last()) {
        check(*first) & check(data[data.len() / 2]) & check(*last)
    } else {
        true
    }
}

/// Checks if every byte of a block passes a check.
#[inline(always)]
fn all_block<const N: usize, F>(block: &[u8; N], check: F) -> bool
where
    F: Fn(u8) -> bool,
{
    let mut failed: u8 = 0;
    for b in block {
        failed |= !check(*b) as u8;
    }
    failed == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_every_byte() {
        // Every length up to a few blocks, with the one failing byte at every position.
        for len in 0..=150 {
            assert!(all(&vec![b'a'; len], |b: u8| b == b'a'), "len={len}");
            for i in 0..len {
                let data: Vec<u8> = (0..len)
                    .map(|j: usize| if i == j { b'b' } else { b'a' })
                    .collect();
                assert!(!all(&data, |b: u8| b == b'a'), "len={len} i={i}");
            }
        }
    }
}
