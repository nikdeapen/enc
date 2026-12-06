/// Checks if every byte of the `data` passes the `check`.
///
/// The bytes are checked in fixed-size blocks without an early exit inside a block, so the checks vectorize.
#[inline(always)]
pub(crate) fn all<F>(data: &[u8], check: F) -> bool
where
    F: Fn(u8) -> bool + Copy,
{
    let (blocks, rest): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    if !blocks.iter().all(|block| all_block(block, check)) {
        return false;
    }
    let (blocks, rest): (&[[u8; 16]], &[u8]) = rest.as_chunks::<16>();
    blocks.iter().all(|block| all_block(block, check)) && rest.iter().all(|b| check(*b))
}

/// Checks if every byte of the `block` passes the `check`.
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
    use crate::data::hex::validate::all;

    #[test]
    fn fn_all() {
        // Every length up to a few blocks, with the one failing byte at every position.
        for len in 0..=150 {
            assert!(all(&vec![b'a'; len], |b| b == b'a'), "len={len}");
            for i in 0..len {
                let data: Vec<u8> = (0..len).map(|j| if i == j { b'b' } else { b'a' }).collect();
                assert!(!all(&data, |b| b == b'a'), "len={len} i={i}");
            }
        }
    }
}
