use crate::bech32::encode::LOWER_CHARS;
use core::mem::MaybeUninit;

/// The value of a byte that is not a char.
///
/// # Note
/// - It has the top bit set. So it's never a 5-bit value.
pub(super) const INVALID: u8 = 0x80;

/// The values of the chars in either case, indexed by char. A byte that is not a char is `INVALID`.
pub(super) static VALUES: [u8; 256] = values();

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
/// # Note
/// - Each 8 chars are 5 bytes. Each 8 bits of the rest are a byte.
#[inline(always)]
pub(super) const fn decoded_len(len: usize) -> usize {
    len / 8 * 5 + len % 8 * 5 / 8
}

/// Decodes the data chars.
///
/// # Note
/// - The `chars` don't include the checksum.
/// - The `target` must be exactly as long as the decoded data.
/// - Every byte of the `target` is written. So it can start uninitialized.
/// - The chars are not validated. So an invalid char decodes as an unspecified value.
#[inline]
pub(super) fn decode(chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    regroup(chars, |c: u8| VALUES[c as usize] & 31, target);
}

/// Decodes the data chars as 5-bit values.
///
/// # Note
/// - The `chars` don't include the checksum.
/// - The `target` must be exactly as long as the `chars`.
/// - Every byte of the `target` is written. So it can start uninitialized.
/// - The chars are not validated. So an invalid char decodes as an unspecified value.
#[inline]
pub(super) fn decode_values(chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), chars.len());

    for (c, t) in chars.iter().zip(target) {
        t.write(VALUES[*c as usize] & 31);
    }
}

/// Regroups the low 5 bits of the values as bytes.
///
/// # Note
/// - The bits left over are dropped.
/// - The `target` must be exactly as long as the bytes.
/// - Every byte of the `target` is written. So it can start uninitialized.
#[inline]
pub(super) fn regroup_as_bytes(values: &[u8], target: &mut [MaybeUninit<u8>]) {
    regroup(values, |value: u8| value & 31, target);
}

/// Regroups the 5-bit values of the items as bytes.
///
/// # Note
/// - The `value` function gets the value of an item.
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

/// Regroups 8 5-bit values as 5 bytes.
#[inline(always)]
fn group_bytes(group: [u8; 8]) -> [u8; 5] {
    let bits: u64 = group
        .iter()
        .fold(0u64, |bits: u64, value: &u8| (bits << 5) | *value as u64);
    let bytes: [u8; 8] = bits.to_be_bytes();
    [bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]
}
