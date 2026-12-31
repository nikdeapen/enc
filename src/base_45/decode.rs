use crate::base_45::encode::CHARS;
use crate::base_45::simd::{MIN_GROUPS_LEN, decode_groups};
use core::mem::MaybeUninit;

/// The weighted value of an invalid char.
///
/// # Note
/// - It makes the sum of its group too big.
/// - It is dropped from the 16 bits of the group.
pub(super) const INVALID: u32 = 0x1_0000;

/// The weighted values of every char at each position of a group.
///
/// # Note
/// - Each is the value of the char times 1, 45 or 2025. An invalid char is `INVALID`.
/// - The sum of a group is its decoded value. So decoding needs no multiplies.
/// - The sum is more than `u16::MAX` if a char is invalid or if the value is too big. So validation
///   is one compare per group.
pub(super) static WEIGHTS: [[u32; 256]; 3] = [weights(1), weights(45), weights(2025)];

/// Creates the values of every char times a weight.
///
/// # Note
/// - An invalid char is `INVALID`.
const fn weights(weight: u32) -> [u32; 256] {
    let mut weights: [u32; 256] = [INVALID; 256];
    let mut i: usize = 0;
    while i < CHARS.len() {
        weights[CHARS[i] as usize] = i as u32 * weight;
        i += 1;
    }
    weights
}

/// Gets the length of `len` chars decoded.
///
/// # Note
/// - Each 3 chars are 2 bytes. If 2 chars are left, they are 1 byte.
/// - The `len` must not be 1 more than a multiple of 3.
#[inline(always)]
pub(super) const fn decoded_len(len: usize) -> usize {
    len / 3 * 2 + len % 3 / 2
}

/// Gets the sum of the weighted values of a group of 3 chars.
///
/// # Note
/// - The sum is its value if it is valid.
#[inline(always)]
pub(super) fn group_sum(group: &[u8; 3]) -> u32 {
    WEIGHTS[0][group[0] as usize] + WEIGHTS[1][group[1] as usize] + WEIGHTS[2][group[2] as usize]
}

/// Gets the sum of the weighted values of the last group of 2 chars.
///
/// # Note
/// - The sum is its value if it is valid.
#[inline(always)]
pub(super) fn last_sum(group: &[u8; 2]) -> u32 {
    WEIGHTS[0][group[0] as usize] + WEIGHTS[1][group[1] as usize]
}

/// Decodes the data.
///
/// # Note
/// - The `data` length must not be 1 more than a multiple of 3.
/// - The `target` must be exactly as long as the decoded data.
/// - An invalid group decodes to unspecified bytes without a panic.
/// - The `target` can start uninitialized. Every byte of it is written.
#[inline]
pub(super) fn decode(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), decoded_len(data.len()));

    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if data.len() < MIN_GROUPS_LEN {
        decode_scalar(data, target);
    } else {
        decode_simd(data, target);
    }
}

/// Decodes the data with SIMD.
///
/// # Note
/// - The rest is decoded one group at a time.
#[inline(never)]
fn decode_simd(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let decoded: usize = decode_groups(data, target);
    // SAFETY: The decoded groups are in the `data`. Their bytes are in the `target`.
    let (data, target): (&[u8], &mut [MaybeUninit<u8>]) = unsafe {
        (
            data.get_unchecked(decoded..),
            target.get_unchecked_mut(decoded / 3 * 2..),
        )
    };
    decode_scalar(data, target);
}

/// Decodes the data one group at a time.
#[inline(always)]
fn decode_scalar(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (groups, rest): (&[[u8; 3]], &[u8]) = data.as_chunks::<3>();
    let (pairs, last): (&mut [[MaybeUninit<u8>; 2]], &mut [MaybeUninit<u8>]) =
        target.as_chunks_mut::<2>();
    for (group, pair) in groups.iter().zip(pairs) {
        // An invalid char adds `INVALID`. It is dropped with the bits past 16.
        let value: u16 = group_sum(group) as u16;
        *pair = value.to_be_bytes().map(MaybeUninit::new);
    }
    if let (&[c, d], [byte]) = (rest, last) {
        byte.write(last_sum(&[c, d]) as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_char_to_its_weighted_values() {
        for c in 0u8..=255 {
            let expected: Option<u32> = CHARS
                .iter()
                .position(|x: &u8| *x == c)
                .map(|v: usize| v as u32);
            for (i, weight) in [1, 45, 2025].into_iter().enumerate() {
                let value: u32 = expected.map_or(INVALID, |v: u32| v * weight);
                assert_eq!(WEIGHTS[i][c as usize], value, "c={c:#04X} i={i}");
            }
        }
    }

    #[test]
    fn gets_the_decoded_len() {
        let test_cases: &[(usize, usize)] = &[(0, 0), (2, 1), (3, 2), (5, 3), (6, 4), (8, 5)];
        for (len, expected) in test_cases {
            assert_eq!(decoded_len(*len), *expected, "len={len}");
        }
    }

    #[test]
    fn sums_the_weighted_values_of_a_group() {
        let test_cases: &[(&[u8], u32)] = &[
            (b"000", 0),
            (b"FGW", 0xFFFF),
            (b"GGW", 0x1_0000),
            (b"00", 0),
            (b"U5", 0xFF),
            (b"V5", 0x100),
        ];
        for (group, expected) in test_cases {
            let sum: u32 = match group {
                [c, d, e] => group_sum(&[*c, *d, *e]),
                [c, d] => last_sum(&[*c, *d]),
                _ => continue,
            };
            assert_eq!(sum, *expected, "group={group:?}");
        }
    }

    #[test]
    fn decodes_short_data() {
        let test_cases: &[(&[u8], &[u8])] = &[
            (b"", b""),
            (b"00", b"\x00"),
            (b"U5", b"\xFF"),
            (b"000", b"\x00\x00"),
            (b"FGW", b"\xFF\xFF"),
            (b"BB8", b"AB"),
            (b"QED8WEX0", b"ietf!"),
            // An invalid char decodes as 0.
            (b"a00", b"\x00\x00"),
            (b"0a", b"\x00"),
        ];
        for (data, expected) in test_cases {
            let mut target: Vec<MaybeUninit<u8>> =
                vec![MaybeUninit::uninit(); decoded_len(data.len())];
            decode(data, &mut target);
            // SAFETY: Every byte was initialized above.
            let decoded: Vec<u8> = target
                .iter()
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect();
            assert_eq!(decoded, *expected, "data={data:?}");
        }
    }

    #[test]
    fn decodes_long_data_like_single_groups() {
        // The data is up to a few blocks.
        let data: Vec<u8> = random_chars();
        for len in (0..=data.len()).filter(|len: &usize| len % 3 != 1) {
            let data: &[u8] = &data[..len];
            let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(len)];
            decode(data, &mut target);
            // SAFETY: Every byte was initialized above.
            let decoded: Vec<u8> = target
                .iter()
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect();
            assert_eq!(decoded, expected(data), "len={len}");
        }
    }

    /// Creates mostly valid chars and then every byte value.
    ///
    /// # Note
    /// - Some of the groups wrap.
    fn random_chars() -> Vec<u8> {
        let mut state: u32 = 1;
        (0..400)
            .map(|i: usize| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                match i % 7 {
                    0 => (state >> 16) as u8,
                    _ => CHARS[(state >> 16) as usize % 45],
                }
            })
            .chain(0..=255)
            .collect()
    }

    /// Decodes the data one group at a time with the sums of the groups.
    fn expected(data: &[u8]) -> Vec<u8> {
        let mut expected: Vec<u8> = Vec::default();
        for group in data.chunks(3) {
            match group {
                [c, d, e] => expected.extend((group_sum(&[*c, *d, *e]) as u16).to_be_bytes()),
                [c, d] => expected.push(last_sum(&[*c, *d]) as u8),
                _ => unreachable!(),
            }
        }
        expected
    }
}
