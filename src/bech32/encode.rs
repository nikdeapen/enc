use crate::Case;
use crate::bech32::Variant;
use crate::bech32::checksum::{checksum_values, step, step_pair};
use core::mem::MaybeUninit;

/// The 32 lowercase chars, indexed by value.
pub(crate) const LOWER_CHARS: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// The 32 uppercase chars, indexed by value.
const UPPER_CHARS: &[u8; 32] = b"QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L";

/// The separator between the human-readable part and the data part.
pub(crate) const SEPARATOR: u8 = b'1';

/// The number of checksum chars at the end of the data.
pub(crate) const CHECKSUM_LEN: usize = 6;

/// Gets the number of chars of `len` bytes.
///
/// Each 5 bytes are 8 chars, and each 5 bits of the rest are a char.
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

/// Gets the length of `len` 5-bit values encoded with an `hrp_len` human-readable part.
///
/// Returns `usize::MAX` if the length overflows.
#[inline(always)]
pub(crate) const fn values_encoded_len(hrp_len: usize, len: usize) -> usize {
    len.saturating_add(hrp_len + 1 + CHECKSUM_LEN)
}

/// Gets the length of the segwit `len` bytes encoded with an `hrp_len` human-readable part.
///
/// The bytes are a version and a program.
///
/// Returns `usize::MAX` if the length overflows.
#[inline(always)]
pub(crate) const fn segwit_encoded_len(hrp_len: usize, len: usize) -> usize {
    match len.checked_sub(1) {
        Some(program_len) => encoded_len(hrp_len, program_len).saturating_add(1),
        None => hrp_len + 1 + CHECKSUM_LEN,
    }
}

/// Gets the variant of the segwit `version`.
///
/// It is bech32 for version 0 and bech32m for the other versions.
#[inline(always)]
pub(crate) const fn segwit_variant(version: u8) -> Variant {
    if version & 31 == 0 {
        Variant::Bech32
    } else {
        Variant::Bech32m
    }
}

/// Encodes the segwit `data` with the `hrp` and the `case` into the `target`.
///
/// The `data` is a version and a program.
///
/// # Note
/// - The `target` must be exactly as long as the encoded data.
/// - Every byte of the `target` is written, so it can start uninitialized.
/// - A version over 31 doesn't fit in a char. It is encoded as 31, which is never valid.
/// - Empty data has no version and no program, and is encoded with bech32m.
#[inline]
pub(crate) fn encode_segwit(
    hrp: &[u8],
    hrp_checksum: u32,
    case: Case,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) {
    debug_assert_eq!(target.len(), segwit_encoded_len(hrp.len(), data.len()));

    let chars: &[u8; 32] = chars(case);
    let (target, checksum_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        split_target(hrp, case, target);
    let mut checksum: u32 = hrp_checksum;
    let mut variant: Variant = Variant::Bech32m;
    if let (Some((version, program)), Some((first, target))) =
        (data.split_first(), target.split_first_mut())
    {
        let version: u8 = (*version).min(31);
        variant = segwit_variant(version);
        checksum = step(checksum, version);
        first.write(chars[version as usize]);
        checksum = encode_data(program, checksum, chars, target);
    }
    encode_checksum(checksum, variant, chars, checksum_target);
}

/// Encodes the `data` with the `hrp`, the `variant` and the `case` into the `target`.
///
/// The `hrp_checksum` is the precomputed checksum of the `hrp`.
///
/// # Note
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(
    hrp: &[u8],
    hrp_checksum: u32,
    variant: Variant,
    case: Case,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) {
    debug_assert_eq!(target.len(), encoded_len(hrp.len(), data.len()));

    let chars: &[u8; 32] = chars(case);
    let (target, checksum_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        split_target(hrp, case, target);
    let checksum: u32 = encode_data(data, hrp_checksum, chars, target);
    encode_checksum(checksum, variant, chars, checksum_target);
}

/// Encodes the 5-bit `values` with the `hrp`, the `variant` and the `case` into the `target`.
///
/// The `hrp_checksum` is the precomputed checksum of the `hrp`.
///
/// # Note
/// - Every byte of the `target` is written, so it can start uninitialized.
/// - Only the low 5 bits of each value are encoded.
#[inline]
pub(crate) fn encode_values(
    hrp: &[u8],
    hrp_checksum: u32,
    variant: Variant,
    case: Case,
    values: &[u8],
    target: &mut [MaybeUninit<u8>],
) {
    debug_assert_eq!(target.len(), values_encoded_len(hrp.len(), values.len()));

    let chars: &[u8; 32] = chars(case);
    let (target, checksum_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        split_target(hrp, case, target);
    let checksum: u32 = encode_value_chars(values, hrp_checksum, chars, target);
    encode_checksum(checksum, variant, chars, checksum_target);
}

/// Gets the chars of the `case`, indexed by value.
#[inline(always)]
const fn chars(case: Case) -> &'static [u8; 32] {
    match case {
        Case::Upper => UPPER_CHARS,
        Case::Lower => LOWER_CHARS,
    }
}

/// Encodes the `hrp` in the `case` and the separator at the start of the `target`.
///
/// Returns the rest of the `target`, split before the checksum.
#[inline(always)]
fn split_target<'t>(
    hrp: &[u8],
    case: Case,
    target: &'t mut [MaybeUninit<u8>],
) -> (&'t mut [MaybeUninit<u8>], &'t mut [MaybeUninit<u8>]) {
    let (prefix, target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(hrp.len() + 1);
    encode_prefix(hrp, case, prefix);
    let len: usize = target.len() - CHECKSUM_LEN;
    target.split_at_mut(len)
}

/// Encodes the `hrp` in the `case` and then the separator into the `target`.
///
/// # Note
/// - The `target` must be exactly as long as them.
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

/// Encodes the `checksum` of the `variant` as the `chars` of its values into the `target`.
///
/// # Note
/// - The `target` must be exactly as long as the values.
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

/// Encodes the `data` as the `chars` of its 5-bit values into the `target`.
///
/// Returns the `checksum`, stepped with the values.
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

/// Encodes the low 5 bits of the `values` as the `chars` of them into the `target`.
///
/// Returns the `checksum`, stepped with the values.
#[inline(always)]
fn encode_value_chars(
    values: &[u8],
    checksum: u32,
    chars: &[u8; 32],
    target: &mut [MaybeUninit<u8>],
) -> u32 {
    let mut checksum: u32 = checksum;
    let (pairs, rest): (&[[u8; 2]], &[u8]) = values.as_chunks::<2>();
    let (target_pairs, target_rest): (&mut [[MaybeUninit<u8>; 2]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<2>();
    for ([first, second], [t0, t1]) in pairs.iter().zip(target_pairs) {
        let (first, second): (u8, u8) = (first & 31, second & 31);
        checksum = step_pair(checksum, first, second);
        t0.write(chars[first as usize]);
        t1.write(chars[second as usize]);
    }
    for (value, t) in rest.iter().zip(target_rest) {
        checksum = step(checksum, value & 31);
        t.write(chars[(value & 31) as usize]);
    }
    checksum
}

/// Regroups the `data` as 5-bit values into the `target`.
///
/// The last value is padded with zero bits.
///
/// # Note
/// - The `target` must be exactly as long as the values.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn regroup_as_values(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), data_chars_len(data.len()));

    let (blocks, rest): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    let (groups, last): (&mut [[MaybeUninit<u8>; 8]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<8>();
    for (block, group) in blocks.iter().zip(groups) {
        *group = block_values(*block).map(MaybeUninit::new);
    }
    let mut block: [u8; 5] = [0; 5];
    block[..rest.len()].copy_from_slice(rest);
    for (value, t) in block_values(block).iter().zip(last) {
        t.write(*value);
    }
}

/// Encodes the 8 values of the 5 bytes of the `block` as chars into the `group`.
///
/// Returns the `checksum`, stepped with the values in pairs.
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

/// Encodes the first values of the 5 bytes of the `block` as chars into the `target`.
///
/// It encodes as many values as the `target` is long.
///
/// Returns the `checksum`, stepped with the values.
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
