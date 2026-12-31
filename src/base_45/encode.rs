use crate::base_45::simd::{MIN_PAIRS_LEN, encode_pairs};
use core::mem::MaybeUninit;

/// The 45 chars, indexed by value, which are the chars of the alphanumeric mode of QR codes.
pub(crate) const CHARS: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Gets the length of `len` bytes encoded.
///
/// Each 2 bytes are 3 chars, and a last odd byte is 2 chars.
/// Returns `usize::MAX` if the length overflows.
#[inline(always)]
pub(crate) const fn encoded_len(len: usize) -> usize {
    (len / 2).saturating_mul(3).saturating_add(len % 2 * 2)
}

/// Encodes the `data` into the `target`.
///
/// # Note
/// - The `target` must be exactly as long as the encoded data.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), encoded_len(data.len()));

    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if data.len() < MIN_PAIRS_LEN {
        encode_scalar(data, target);
    } else {
        encode_simd(data, target);
    }
}

/// Encodes the `data` into the `target` with SIMD, and then the rest one pair at a time.
#[inline(never)]
fn encode_simd(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let encoded: usize = encode_pairs(data, target);
    // SAFETY: The encoded pairs are in the `data`, and their chars are in the `target`.
    let (data, target): (&[u8], &mut [MaybeUninit<u8>]) = unsafe {
        (
            data.get_unchecked(encoded..),
            target.get_unchecked_mut(encoded / 2 * 3..),
        )
    };
    encode_scalar(data, target);
}

/// Encodes the `data` into the `target` one pair at a time.
#[inline(always)]
fn encode_scalar(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (pairs, rest): (&[[u8; 2]], &[u8]) = data.as_chunks::<2>();
    let (groups, last): (&mut [[MaybeUninit<u8>; 3]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<3>();
    for (pair, group) in pairs.iter().zip(groups) {
        *group = chars(u16::from_be_bytes(*pair)).map(MaybeUninit::new);
    }
    if let ([byte], [first, second]) = (rest, last) {
        let [c, d, _]: [u8; 3] = chars(*byte as u16);
        first.write(c);
        second.write(d);
    }
}

/// Gets the 3 base-45 chars of the `value`, the least significant first.
#[inline(always)]
const fn chars(value: u16) -> [u8; 3] {
    let [a, b, c]: [u8; 3] = digits(value);
    // SAFETY: Each digit is a remainder of a division by 45.
    // Or it is the top digit of a `u16`, which is at most 32.
    unsafe { [char_unchecked(a), char_unchecked(b), char_unchecked(c)] }
}

/// Gets the 3 base-45 digits of the `value`, the least significant first.
#[inline(always)]
const fn digits(value: u16) -> [u8; 3] {
    let value: u32 = value as u32;
    let high: u32 = div_45(value);
    let top: u32 = div_45(high);
    [
        (value - high * 45) as u8,
        (high - top * 45) as u8,
        top as u8,
    ]
}

/// Divides the `value` by 45 with one multiply.
///
/// # Note
/// - The `value` must fit in a `u16`, for which the multiply is exact.
/// - A plain division by 2025 needs a longer sequence, since its multiplier doesn't fit in 32 bits.
#[inline(always)]
const fn div_45(value: u32) -> u32 {
    (value * 46_604) >> 21
}

/// Gets the char of the `digit`.
///
/// # Safety
/// - The `digit` must be less than 45.
#[inline(always)]
const unsafe fn char_unchecked(digit: u8) -> u8 {
    debug_assert!(digit < 45);
    // SAFETY: The caller ensures the `digit` is less than 45.
    unsafe { *CHARS.as_ptr().add(digit as usize) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gets_the_encoded_len() {
        let test_cases: &[(usize, usize)] = &[(0, 0), (1, 2), (2, 3), (3, 5), (4, 6), (5, 8)];
        for (len, expected) in test_cases {
            assert_eq!(encoded_len(*len), *expected, "len={len}");
        }
    }

    #[test]
    fn divides_every_value_by_45() {
        for value in 0..=u16::MAX as u32 {
            assert_eq!(div_45(value), value / 45, "value={value}");
        }
    }

    #[test]
    fn gets_the_digits_of_every_value() {
        for value in 0..=u16::MAX {
            let [c, d, e]: [u8; 3] = digits(value);
            assert!(c < 45 && d < 45 && e < 45, "value={value}");
            let decoded: u32 = c as u32 + d as u32 * 45 + e as u32 * 2025;
            assert_eq!(decoded, value as u32, "value={value}");
        }
    }

    #[test]
    fn encodes_short_data() {
        let test_cases: &[(&[u8], &[u8])] = &[
            (b"", b""),
            (b"\x00", b"00"),
            (b"\xFF", b"U5"),
            (b"\x00\x00", b"000"),
            (b"\xFF\xFF", b"FGW"),
            (b"AB", b"BB8"),
            (b"ietf!", b"QED8WEX0"),
        ];
        for (data, expected) in test_cases {
            let mut target: Vec<MaybeUninit<u8>> =
                vec![MaybeUninit::uninit(); encoded_len(data.len())];
            encode(data, &mut target);
            // SAFETY: Every byte was initialized above.
            let encoded: Vec<u8> = target
                .iter()
                .map(|c: &MaybeUninit<u8>| unsafe { c.assume_init() })
                .collect();
            assert_eq!(encoded, *expected, "data={data:?}");
            assert!(
                encoded.iter().all(|c: &u8| CHARS.contains(c)),
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encodes_long_data_like_single_pairs() {
        // Every length up to a few blocks, with each length of a last block.
        let data: Vec<u8> = (0..200u32).map(|i: u32| (i * 167 + 13) as u8).collect();
        for len in 0..=data.len() {
            let data: &[u8] = &data[..len];
            let mut expected: Vec<u8> = Vec::default();
            for pair in data.chunks(2) {
                let value: u16 = pair
                    .iter()
                    .fold(0, |value: u16, b: &u8| value << 8 | *b as u16);
                let digits: [u8; 3] = digits(value);
                expected.extend(
                    digits[..pair.len() + 1]
                        .iter()
                        .map(|d: &u8| CHARS[*d as usize]),
                );
            }
            let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); encoded_len(len)];
            encode(data, &mut target);
            // SAFETY: Every byte was initialized above.
            let encoded: Vec<u8> = target
                .iter()
                .map(|c: &MaybeUninit<u8>| unsafe { c.assume_init() })
                .collect();
            assert_eq!(encoded, expected, "len={len}");
        }
    }
}
