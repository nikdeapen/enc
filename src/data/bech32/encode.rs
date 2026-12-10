use crate::Case;
use crate::bech32::Variant;
use crate::data::bech32::checksum::{checksum_values, hrp_checksum, step, step_pair};
use core::mem::MaybeUninit;

/// The 32 lowercase chars, indexed by value.
pub(crate) const LOWER_CHARS: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// The 32 uppercase chars, indexed by value.
const UPPER_CHARS: &[u8; 32] = b"QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L";

/// The separator between the human-readable part & the data part.
pub(crate) const SEPARATOR: u8 = b'1';

/// The number of checksum chars at the end of the data.
pub(crate) const CHECKSUM_LEN: usize = 6;

/// Gets the number of chars of `len` bytes: 8 chars for each 5 bytes, & a char for each 5 bits of the rest.
///
/// Returns `usize::MAX` if the number overflows.
#[inline(always)]
pub(crate) const fn data_chars_len(len: usize) -> usize {
    (len / 5)
        .saturating_mul(8)
        .saturating_add((len % 5 * 8).div_ceil(5))
}

/// Gets the length of `len` bytes encoded with an `hrp_len` human-readable part.
///
/// Returns `usize::MAX` if the length overflows.
#[inline(always)]
pub(crate) const fn encoded_len(hrp_len: usize, len: usize) -> usize {
    data_chars_len(len).saturating_add(hrp_len + 1 + CHECKSUM_LEN)
}

/// Encodes the `data` with the `hrp`, the `variant` & the `case` into the `target`, which is exactly as long as the encoded data.
///
/// # Note
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(
    hrp: &[u8],
    variant: Variant,
    case: Case,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) {
    debug_assert_eq!(target.len(), encoded_len(hrp.len(), data.len()));

    let chars: &[u8; 32] = match case {
        Case::Upper => UPPER_CHARS,
        Case::Lower => LOWER_CHARS,
    };
    let (prefix, target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(hrp.len() + 1);
    encode_prefix(hrp, case, prefix);
    let (target, checksum_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(target.len() - CHECKSUM_LEN);
    let checksum: u32 = encode_data(data, hrp_checksum(hrp), chars, target);
    encode_checksum(checksum, variant, chars, checksum_target);
}

/// Encodes the `hrp` in the `case` & then the separator into the `target`, which is exactly as long as them.
#[inline(always)]
fn encode_prefix(hrp: &[u8], case: Case, target: &mut [MaybeUninit<u8>]) {
    for (c, t) in hrp.iter().zip(target.iter_mut()) {
        t.write(match case {
            Case::Upper => c.to_ascii_uppercase(),
            Case::Lower => c.to_ascii_lowercase(),
        });
    }
    target[hrp.len()].write(SEPARATOR);
}

/// Encodes the `checksum` of the `variant` as the `chars` of its values into the `target`, which is exactly as long as them.
#[inline(always)]
fn encode_checksum(
    checksum: u32,
    variant: Variant,
    chars: &[u8; 32],
    target: &mut [MaybeUninit<u8>],
) {
    for (value, t) in checksum_values(checksum, variant).iter().zip(target) {
        t.write(chars[*value as usize]);
    }
}

/// Encodes the `data` as the `chars` of its 5-bit values into the `target` & steps the `checksum` with the values.
///
/// Returns the stepped `checksum`.
#[inline(always)]
fn encode_data(
    data: &[u8],
    checksum: u32,
    chars: &[u8; 32],
    target: &mut [MaybeUninit<u8>],
) -> u32 {
    let mut checksum: u32 = checksum;
    let (blocks, rest): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    let (groups, last): (&mut [[MaybeUninit<u8>; 8]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<8>();
    for (block, group) in blocks.iter().zip(groups) {
        checksum = encode_full_block(*block, checksum, chars, group);
    }
    let mut block: [u8; 5] = [0; 5];
    block[..rest.len()].copy_from_slice(rest);
    encode_last_block(block, checksum, chars, last)
}

/// Encodes the 8 values of the 5 bytes of the `block` as chars into the `group` & steps the `checksum` with them in pairs.
#[inline(always)]
fn encode_full_block(
    block: [u8; 5],
    checksum: u32,
    chars: &[u8; 32],
    group: &mut [MaybeUninit<u8>; 8],
) -> u32 {
    let values: [u8; 8] = block_values(block);
    let mut checksum: u32 = checksum;
    for [first, second] in values.as_chunks::<2>().0 {
        checksum = step_pair(checksum, *first, *second);
    }
    *group = values.map(|value| MaybeUninit::new(chars[value as usize]));
    checksum
}

/// Encodes the first values of the 5 bytes of the `block`, as many as the `target` is long, as chars into it & steps the `checksum` with them.
#[inline(always)]
fn encode_last_block(
    block: [u8; 5],
    checksum: u32,
    chars: &[u8; 32],
    target: &mut [MaybeUninit<u8>],
) -> u32 {
    let mut checksum: u32 = checksum;
    for (value, t) in block_values(block).iter().zip(target) {
        checksum = step(checksum, *value);
        t.write(chars[*value as usize]);
    }
    checksum
}

/// Gets the 8 5-bit values of the 5 bytes of the `block`, the most significant first.
#[inline(always)]
fn block_values(block: [u8; 5]) -> [u8; 8] {
    let [a, b, c, d, e]: [u8; 5] = block;
    let bits: u64 = u64::from_be_bytes([0, 0, 0, a, b, c, d, e]);
    core::array::from_fn(|i| ((bits >> (35 - 5 * i)) & 31) as u8)
}
