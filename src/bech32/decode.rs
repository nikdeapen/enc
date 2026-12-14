use crate::bech32::encode::LOWER_CHARS;
use core::mem::MaybeUninit;

/// The value of a byte that is not a char, which has the top bit so it's never a 5-bit value.
pub(crate) const INVALID: u8 = 0x80;

/// The values of the chars in either case, indexed by char, with `INVALID` for the other bytes.
pub(crate) static VALUES: [u8; 256] = values();

/// Creates the values of the chars in either case.
const fn values() -> [u8; 256] {
    let mut values: [u8; 256] = [INVALID; 256];
    let mut value: usize = 0;
    while value < 32 {
        let c: u8 = LOWER_CHARS[value];
        values[c as usize] = value as u8;
        values[c.to_ascii_uppercase() as usize] = value as u8;
        value += 1;
    }
    values
}

/// Gets the number of bytes of `len` chars.
///
/// Each 8 chars are 5 bytes, and each 8 bits of the rest are a byte.
#[inline(always)]
pub(crate) const fn decoded_len(len: usize) -> usize {
    len / 8 * 5 + len % 8 * 5 / 8
}

/// Decodes the data `chars`, without the checksum, into the `target`.
///
/// # Note
/// - The `target` must be exactly as long as the decoded data.
/// - Every byte of the `target` is written, so it can start uninitialized.
/// - The chars are not validated, so an invalid char decodes as an unspecified value.
#[inline]
pub(crate) fn decode(chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    regroup(chars, |c| VALUES[c as usize] & 31, target);
}

/// Decodes the data `chars`, without the checksum, as 5-bit values into the `target`.
///
/// # Note
/// - The `target` must be exactly as long as the `chars`.
/// - Every byte of the `target` is written, so it can start uninitialized.
/// - The chars are not validated, so an invalid char decodes as an unspecified value.
#[inline]
pub(crate) fn decode_values(chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), chars.len());

    for (c, t) in chars.iter().zip(target) {
        t.write(VALUES[*c as usize] & 31);
    }
}

/// Regroups the low 5 bits of the `values` as bytes into the `target`.
///
/// The bits left over are dropped.
///
/// # Note
/// - The `target` must be exactly as long as the bytes.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn regroup_as_bytes(values: &[u8], target: &mut [MaybeUninit<u8>]) {
    regroup(values, |value| value & 31, target);
}

/// Regroups the 5-bit values of the `items`, which the `value` gets, as bytes into the `target`.
///
/// # Note
/// - The `target` must be exactly as long as the bytes.
#[inline(always)]
fn regroup<F>(items: &[u8], value: F, target: &mut [MaybeUninit<u8>])
where
    F: Fn(u8) -> u8,
{
    debug_assert_eq!(target.len(), decoded_len(items.len()));

    let (groups, rest): (&[[u8; 8]], &[u8]) = items.as_chunks::<8>();
    let (blocks, last): (&mut [[MaybeUninit<u8>; 5]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<5>();
    for (group, block) in groups.iter().zip(blocks) {
        *block = group_bytes(group.map(&value)).map(MaybeUninit::new);
    }
    let mut group: [u8; 8] = [0; 8];
    for (v, item) in group.iter_mut().zip(rest) {
        *v = value(*item);
    }
    for (b, t) in group_bytes(group).iter().zip(last) {
        t.write(*b);
    }
}

/// Regroups the 8 5-bit values of the `group` as 5 bytes.
#[inline(always)]
fn group_bytes(group: [u8; 8]) -> [u8; 5] {
    let bits: u64 = group
        .iter()
        .fold(0u64, |bits, value| (bits << 5) | *value as u64);
    let bytes: [u8; 8] = bits.to_be_bytes();
    [bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]
}
