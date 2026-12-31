use core::mem::MaybeUninit;

/// The most target bytes the encoding of a 16-byte block writes.
///
/// # Note
/// - This includes the extra bytes of its shuffles.
const ENCODE_BLOCK_WRITE: usize = 48;

/// The most target bytes the decoding of a 16-byte block writes.
///
/// # Note
/// - This includes the extra bytes of its shuffles.
const DECODE_BLOCK_WRITE: usize = 16;

/// Encodes the full 16-byte blocks and gets how many bytes it encoded and how many it wrote.
///
/// # Note
/// - It uses the `encode_block` fn while the `target` has room for the extra bytes of the shuffles.
/// - Then it uses the `encode_plain` fn. It stops at a block with an escaped byte.
/// - The `encode_block` fn encodes the first 16 bytes of its data and returns their encoded length.
/// - The `encode_plain` fn writes 16 bytes directly when none of them are escaped.
/// - It returns whether it wrote them.
#[inline(always)]
pub(crate) fn encode(
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    encode_block: impl Fn(&[u8], &mut [MaybeUninit<u8>]) -> usize,
    encode_plain: impl Fn(&[u8], &mut [MaybeUninit<u8>]) -> bool,
) -> (usize, usize) {
    let (mut start, mut t): (usize, usize) = (0, 0);
    while start + 16 <= data.len() && target.len() - t >= ENCODE_BLOCK_WRITE {
        t += encode_block(&data[start..], &mut target[t..]);
        start += 16;
    }
    while start + 16 <= data.len() && target.len() - t >= 16 {
        if !encode_plain(&data[start..], &mut target[t..]) {
            break;
        }
        start += 16;
        t += 16;
    }
    (start, t)
}

/// Decodes the full 16-byte blocks and gets how many chars it decoded and how many bytes it wrote.
///
/// # Note
/// - It stops when the `target` has no room for the extra bytes of the shuffles.
/// - Each block has the 2 chars after it. They can end its escapes.
/// - The `decode_block` fn decodes the 16 chars at the start of its data.
/// - It skips the hex chars of the carry from the last block.
/// - It returns the length of the decoded chars and the carry for the next block.
#[inline(always)]
pub(crate) fn decode(
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    decode_block: impl Fn(&[u8], u32, &mut [MaybeUninit<u8>]) -> (usize, u32),
) -> (usize, usize) {
    let (mut start, mut t, mut carry): (usize, usize, u32) = (0, 0, 0);
    while start + 18 <= data.len() && target.len() - t >= DECODE_BLOCK_WRITE {
        let len: usize;
        (len, carry) = decode_block(&data[start..], carry, &mut target[t..]);
        (start, t) = (start + 16, t + len);
    }
    // The `carry` has a bit for each hex char at the start of the rest.
    // The escape before it decoded those chars.
    (start + carry.count_ones() as usize, t)
}

/// Gets how many bytes of the data it counted and how many of them are escaped.
///
/// # Note
/// - It counts 64-byte blocks first and then the rest with 16-byte loads.
/// - The `mask_16` fn returns a 16-bit mask of the lanes in the first 16 bytes that are escaped.
#[inline(always)]
pub(crate) fn count_needs(
    data: &[u8],
    count_64: impl Fn(&[u8; 64]) -> usize,
    mask_16: impl Fn(&[u8]) -> u32,
) -> (usize, usize) {
    if data.len() < 16 {
        return (0, 0);
    }
    let (blocks, rest): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    let mut needs: usize = blocks.iter().map(count_64).sum();
    let (chunks, tail): (&[[u8; 16]], &[u8]) = rest.as_chunks::<16>();
    for chunk in chunks {
        needs += mask_16(chunk).count_ones() as usize;
    }
    if !tail.is_empty() {
        let mask: u32 = mask_16(&data[data.len() - 16..]);
        needs += (mask >> (16 - tail.len())).count_ones() as usize;
    }
    (data.len(), needs)
}

/// Checks the data up to its last 2 chars and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a block fails the check.
/// - The `check` fn checks a 16-byte block. Each block has the 2 chars after it.
#[inline(always)]
pub(crate) fn check(data: &[u8], check: impl Fn(&[u8]) -> bool) -> Option<usize> {
    if data.len() < 18 {
        return Some(0);
    }
    let mut start: usize = 0;
    while start + 18 <= data.len() {
        if !check(&data[start..]) {
            return None;
        }
        start += 16;
    }
    if start + 2 < data.len() && !check(&data[data.len() - 18..]) {
        return None;
    }
    Some(data.len() - 2)
}

/// Gets how many bytes of the data it counted and how many escapes start in them.
///
/// # Note
/// - The `mask` fn returns a 16-bit mask of the lanes of a 16-byte block that start an escape.
/// - Each block has the 2 chars after it.
#[inline(always)]
pub(crate) fn count_escapes(data: &[u8], mask: impl Fn(&[u8]) -> u32) -> (usize, usize) {
    if data.len() < 18 {
        return (0, 0);
    }
    let (mut start, mut escapes): (usize, usize) = (0, 0);
    while start + 18 <= data.len() {
        escapes += mask(&data[start..]).count_ones() as usize;
        start += 16;
    }
    if start + 2 < data.len() {
        let last: usize = data.len() - 18;
        escapes += (mask(&data[last..]) >> (start - last)).count_ones() as usize;
    }
    // The last 2 bytes cannot start a 3-byte escape. So every byte is counted.
    (data.len(), escapes)
}
