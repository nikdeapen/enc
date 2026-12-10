use crate::data::percent::simd::padding::{copy_data, padded, tail_len};
use crate::data::util::copy_short;
use core::mem::MaybeUninit;

/// An upper bound of the `target` bytes the encoding of a block writes, with the extra bytes of its shuffles.
const ENCODE_BLOCK_WRITE: usize = 64;

/// The most `target` bytes the decoding of a block writes, with the extra bytes of its shuffles.
const DECODE_BLOCK_WRITE: usize = 16;

/// Encodes the `data` into the `target`, as full 16-byte blocks & then as padded blocks of its tail.
///
/// Returns the number of `data` bytes encoded & the number of `target` bytes written.
///
/// # Note
/// - The `encode_block` fn encodes the 16 bytes at the start of its data, & returns their length.
/// - The `is_copied` fn checks if each of the 64 bytes of the padded tail is encoded as itself.
/// - The `encode_partial_block` fn encodes the first lanes of the 16 bytes at the start of its data, & returns their length.
#[inline(always)]
pub(crate) fn encode(
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    encode_block: impl Fn(&[u8], &mut [MaybeUninit<u8>]) -> usize,
    is_copied: impl Fn(&[u8; 64]) -> bool,
    encode_partial_block: impl Fn(&[u8], usize, &mut [MaybeUninit<u8>]) -> usize,
) -> (usize, usize) {
    let (encoded, written): (usize, usize) = encode_full_blocks(data, target, encode_block);
    let tail: &[u8] = &data[encoded..];
    let tail: usize = encode_tail(
        tail,
        &mut target[written..],
        is_copied,
        encode_partial_block,
    );
    (data.len(), written + tail)
}

/// Encodes the full 16-byte blocks of the `data` into the `target`, while it has room for the extra bytes of the shuffles.
///
/// Returns the number of `data` bytes encoded & the number of `target` bytes written.
#[inline(always)]
fn encode_full_blocks(
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    encode_block: impl Fn(&[u8], &mut [MaybeUninit<u8>]) -> usize,
) -> (usize, usize) {
    let (mut start, mut t): (usize, usize) = (0, 0);
    while start + 16 <= data.len() && target.len() - t >= ENCODE_BLOCK_WRITE {
        t += encode_block(&data[start..], &mut target[t..]);
        start += 16;
    }
    (start, t)
}

/// Encodes the `tail` of the data into the `target`, as padded blocks.
///
/// Returns the number of `target` bytes written.
///
/// # Note
/// - The full blocks leave fewer than `ENCODE_BLOCK_WRITE` bytes.
#[inline(always)]
fn encode_tail(
    tail: &[u8],
    target: &mut [MaybeUninit<u8>],
    is_copied: impl Fn(&[u8; 64]) -> bool,
    encode_partial_block: impl Fn(&[u8], usize, &mut [MaybeUninit<u8>]) -> usize,
) -> usize {
    let blocks: [u8; 64] = padded(tail);
    // A tail encoded as itself is copied, which is faster for short data.
    if is_copied(&blocks) {
        copy_data(tail, &mut target[..tail.len()]);
        return tail.len();
    }

    let mut t: usize = 0;
    for start in (0..tail.len()).step_by(16) {
        let lanes: usize = (tail.len() - start).min(16);
        t += encode_partial_block(&blocks[start..], lanes, &mut target[t..]);
    }
    t
}

/// Decodes the `data` into the `target`, as full 16-byte blocks & then as padded blocks of its tail.
///
/// Returns the number of `data` bytes decoded & the number of `target` bytes written.
///
/// # Note
/// - Each block has the 2 chars after it, which can end its escapes.
/// - The `decode_block` fn decodes the 16 chars at the start of its data, without the hex chars of the carry from the last block.
/// - It returns the length of the decoded chars & the carry for the next block.
/// - The `has_special` fn checks if the 48 chars of the padded tail before the 2 chars after them have a `%`, or a `+` in form.
/// - The `decode_partial_block` fn decodes the first lanes of the 16 chars at the start of its data, like the `decode_block` fn.
#[inline(always)]
pub(crate) fn decode(
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    decode_block: impl Fn(&[u8], u32, &mut [MaybeUninit<u8>]) -> (usize, u32),
    has_special: impl Fn(&[u8; 50]) -> bool,
    decode_partial_block: impl Fn(&[u8], u32, usize, &mut [MaybeUninit<u8>]) -> (usize, u32),
) -> (usize, usize) {
    let (decoded, written, carry): (usize, usize, u32) =
        decode_full_blocks(data, target, decode_block);
    // The `carry` has a bit for each hex char at the start of the tail, which the escape before it decoded.
    let tail: &[u8] = &data[decoded + carry.count_ones() as usize..];
    let tail: usize = decode_tail(
        tail,
        &mut target[written..],
        has_special,
        decode_partial_block,
    );
    (data.len(), written + tail)
}

/// Decodes the full 16-byte blocks of the `data` into the `target`, while it has room for the extra bytes of the shuffles.
///
/// Returns the number of `data` bytes decoded, the number of `target` bytes written & the carry for the next block.
#[inline(always)]
fn decode_full_blocks(
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    decode_block: impl Fn(&[u8], u32, &mut [MaybeUninit<u8>]) -> (usize, u32),
) -> (usize, usize, u32) {
    let (mut start, mut t, mut carry): (usize, usize, u32) = (0, 0, 0);
    while start + 18 <= data.len() && target.len() - t >= DECODE_BLOCK_WRITE {
        let len: usize;
        (len, carry) = decode_block(&data[start..], carry, &mut target[t..]);
        (start, t) = (start + 16, t + len);
    }
    (start, t, carry)
}

/// Decodes the `tail` of the data into the `target`, as padded blocks.
///
/// Returns the number of `target` bytes written.
///
/// # Note
/// - The full blocks leave at most 48 bytes.
#[inline(always)]
fn decode_tail(
    tail: &[u8],
    target: &mut [MaybeUninit<u8>],
    has_special: impl Fn(&[u8; 50]) -> bool,
    decode_partial_block: impl Fn(&[u8], u32, usize, &mut [MaybeUninit<u8>]) -> (usize, u32),
) -> usize {
    let blocks: [u8; 50] = padded(tail);
    // A tail that decodes as itself is copied, which is faster for short data.
    if !has_special(&blocks) {
        copy_data(tail, &mut target[..tail.len()]);
        return tail.len();
    }

    let (mut t, mut carry): (usize, u32) = (0, 0);
    for start in (0..tail.len()).step_by(16) {
        let lanes: usize = (tail.len() - start).min(16);
        let len: usize;
        (len, carry) = decode_partial_block(&blocks[start..], carry, lanes, &mut target[t..]);
        t += len;
    }
    t
}

/// Copies the coded halves of a partial block with the `lanes` from the `buffer` into the `target`, without the chars of its pad lanes.
///
/// Returns the length copied.
///
/// # Note
/// - The `halves` are the start & the length of each half in the `buffer`.
/// - Each pad lane is coded as one char at the end of its half.
#[inline(always)]
pub(crate) fn copy_halves(
    buffer: &[MaybeUninit<u8>],
    halves: [(usize, usize); 2],
    lanes: usize,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let [(first_start, first), (second_start, second)]: [(usize, usize); 2] = halves;
    let first: usize = first - (8 - lanes.min(8));
    let second: usize = second - (16 - lanes.max(8));
    copy_short(
        &buffer[first_start..first_start + first],
        &mut target[..first],
    );
    copy_short(
        &buffer[second_start..second_start + second],
        &mut target[first..first + second],
    );
    first + second
}

/// Counts the chars of the `data` that need encoding with the `count` fn of each 64-byte block, & then of the padded block of its tail.
///
/// Returns the number of `data` bytes counted & the number of chars that need encoding.
///
/// # Note
/// - The pad bytes never need encoding.
#[inline(always)]
pub(crate) fn count_needs(data: &[u8], count: impl Fn(&[u8; 64]) -> usize) -> (usize, usize) {
    let (blocks, tail): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    let tail: [u8; 64] = padded(tail);
    let needs: usize = blocks.iter().chain([&tail]).map(count).sum();
    (data.len(), needs)
}

/// Checks the `data` with the `check` fn of each 16-byte block, which has the 2 chars after it.
///
/// Returns the number of `data` bytes checked, or `None` if a block fails the check.
#[inline(always)]
pub(crate) fn check(data: &[u8], check: impl Fn(&[u8]) -> bool) -> Option<usize> {
    each_block(data, check).then_some(data.len())
}

/// Counts the escapes in the `data` with the `count` fn of each 16-byte block, which has the 2 chars after it.
///
/// Returns the number of `data` bytes counted & the number of escapes in them.
#[inline(always)]
pub(crate) fn count_escapes(data: &[u8], count: impl Fn(&[u8]) -> usize) -> (usize, usize) {
    let mut escapes: usize = 0;
    each_block(data, |block| {
        escapes += count(block);
        true
    });
    (data.len(), escapes)
}

/// Runs the `f` fn on the 16-byte blocks of the `data` & then on the padded blocks of its tail, while it returns `true`.
///
/// Returns `false` if the `f` fn returned `false`.
///
/// # Note
/// - The `f` fn gets the data from the start of a block, which has the 2 chars after it.
#[inline(always)]
fn each_block(data: &[u8], mut f: impl FnMut(&[u8]) -> bool) -> bool {
    let Some(start): Option<usize> = each_full_block(data, &mut f) else {
        return false;
    };
    let tail: [u8; 34] = padded(&data[start..]);
    each_full_block(&tail[..tail_len(data, start)], &mut f).is_some()
}

/// Runs the `f` fn on the full 16-byte blocks of the `data` that have the 2 chars after them, while it returns `true`.
///
/// Returns the number of `data` bytes in the blocks, or `None` if the `f` fn returned `false`.
#[inline(always)]
fn each_full_block(data: &[u8], f: &mut impl FnMut(&[u8]) -> bool) -> Option<usize> {
    let mut start: usize = 0;
    while start + 18 <= data.len() {
        if !f(&data[start..]) {
            return None;
        }
        start += 16;
    }
    Some(start)
}
