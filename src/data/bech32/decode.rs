use crate::data::bech32::encode::LOWER_CHARS;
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

/// Gets the number of bytes of `len` chars: 5 bytes for each 8 chars, & a byte for each 8 bits of the rest.
#[inline(always)]
pub(crate) const fn decoded_len(len: usize) -> usize {
    len / 8 * 5 + len % 8 * 5 / 8
}

/// Decodes the data `chars`, without the checksum, into the `target`, which is exactly as long as the decoded data.
///
/// # Note
/// - Every byte of the `target` is written, so it can start uninitialized.
/// - The chars are not validated, so an invalid char decodes as an unspecified value.
#[inline]
pub(crate) fn decode(chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), decoded_len(chars.len()));

    let (groups, rest): (&[[u8; 8]], &[u8]) = chars.as_chunks::<8>();
    let (blocks, last): (&mut [[MaybeUninit<u8>; 5]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<5>();
    for (group, block) in groups.iter().zip(blocks) {
        *block = decode_group(*group).map(MaybeUninit::new);
    }
    let mut group: [u8; 8] = [LOWER_CHARS[0]; 8];
    group[..rest.len()].copy_from_slice(rest);
    for (b, t) in decode_group(group).iter().zip(last) {
        t.write(*b);
    }
}

/// Decodes the 8 chars of the `group` as 5 bytes.
#[inline(always)]
fn decode_group(group: [u8; 8]) -> [u8; 5] {
    let bits: u64 = group.iter().fold(0u64, |bits, c| {
        (bits << 5) | (VALUES[*c as usize] & 31) as u64
    });
    let bytes: [u8; 8] = bits.to_be_bytes();
    [bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]]
}
