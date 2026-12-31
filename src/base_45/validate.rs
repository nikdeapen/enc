use crate::base_45::decode::{group_sum, last_sum};
use crate::base_45::simd::{MIN_VALID_LEN, valid_groups};

/// Checks if the data is valid.
///
/// # Note
/// - Valid data is groups of 3 chars with values that fit in 2 bytes.
/// - It may end with 2 chars with a value that fits in a byte.
#[inline]
pub(super) fn is_valid(data: &[u8]) -> bool {
    if data.len() % 3 == 1 {
        return false;
    }
    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if data.len() < MIN_VALID_LEN {
        is_valid_scalar(data)
    } else {
        is_valid_simd(data)
    }
}

/// Checks if the data is valid with SIMD.
///
/// # Note
/// - The rest is checked one block of groups at a time.
#[inline(never)]
fn is_valid_simd(data: &[u8]) -> bool {
    let Some(checked): Option<usize> = valid_groups(data) else {
        return false;
    };
    // SAFETY: The checked chars are in the `data`.
    is_valid_scalar(unsafe { data.get_unchecked(checked..) })
}

/// Checks if the data is valid one block of groups at a time.
#[inline(always)]
fn is_valid_scalar(data: &[u8]) -> bool {
    let (groups, rest): (&[[u8; 3]], &[u8]) = data.as_chunks::<3>();
    let is_valid_rest: bool = match rest {
        [] => true,
        &[c, d] => last_sum(&[c, d]) <= u8::MAX as u32,
        _ => false,
    };
    // The blocks of groups are checked without a branch per group.
    // The checking stops at the first invalid block.
    is_valid_rest
        && groups.chunks(32).all(|groups: &[[u8; 3]]| {
            let max: u32 = groups
                .iter()
                .fold(0, |max: u32, group: &[u8; 3]| max.max(group_sum(group)));
            max <= u16::MAX as u32
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_45::encode::{CHARS, encode};
    use core::mem::MaybeUninit;

    #[test]
    fn checks_if_data_is_valid() {
        let test_cases: &[(&[u8], bool)] = &[
            (b"", true),
            (b"0", false),
            (b"00", true),
            (b"000", true),
            (b"0000", false),
            (b"U5", true),
            (b"V5", false),
            (b"FGW", true),
            (b"GGW", false),
            (b"ZZZ", false),
            (b"QED8WEX0", true),
            (b"QED8WEX", false),
            (b"QED8WeX0", false),
            (b"QED8WEX\x00", false),
            (b"a00", false),
            (b"0a0", false),
            (b"00a", false),
        ];
        for (data, expected) in test_cases {
            assert_eq!(is_valid(data), *expected, "data={data:?}");
        }
    }

    #[test]
    fn checks_every_byte() {
        // Every byte value at a few positions of a few blocks of groups.
        for b in 0u8..=255 {
            let value: Option<usize> = CHARS.iter().position(|c: &u8| *c == b);
            for len in [3, 96, 99, 300] {
                for i in [0, len / 2, len - 1] {
                    // The last char of a group is worth 2025.
                    // So only the values up to 32 fit with zeros.
                    let valid: bool = value.is_some_and(|v: usize| i % 3 != 2 || v <= 32);
                    let data: Vec<u8> = (0..len)
                        .map(|j: usize| if i == j { b } else { b'0' })
                        .collect();
                    assert_eq!(is_valid(&data), valid, "b={b:#04X} len={len} i={i}");
                }
            }
        }
    }

    #[test]
    fn checks_edited_data_like_single_groups() {
        // Valid data with an invalid char or a group at the edge of `u16::MAX` at each position.
        // The data is at a few lengths.
        let bytes: Vec<u8> = (0..200u32).map(|i: u32| (i * 167 + 13) as u8).collect();
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); 300];
        encode(&bytes, &mut target);
        // SAFETY: Every byte was initialized above.
        let data: Vec<u8> = target
            .iter()
            .map(|c: &MaybeUninit<u8>| unsafe { c.assume_init() })
            .collect();
        assert!(is_valid(&data));
        for len in [0, 24, 47, 48, 72, 96, 120, 290, 300] {
            for i in 0..len {
                for edited in edits(&data[..len], i) {
                    assert_eq!(
                        is_valid(&edited),
                        is_each_group_valid(&edited),
                        "len={len} i={i} edited={edited:?}"
                    );
                }
            }
        }
    }

    /// Creates copies of the data with an invalid char at an index.
    ///
    /// # Note
    /// - If a group starts at `i`, there are also copies with a group at the edge of `u16::MAX`.
    fn edits(data: &[u8], i: usize) -> Vec<Vec<u8>> {
        let mut edits: Vec<Vec<u8>> = Vec::default();
        for c in *b"a@\x80" {
            let mut edited: Vec<u8> = data.to_vec();
            edited[i] = c;
            edits.push(edited);
        }
        if i.is_multiple_of(3) && i + 3 <= data.len() {
            for group in [b"FGW", b"GGW", b"::W", b":::", b"00X"] {
                let mut edited: Vec<u8> = data.to_vec();
                edited[i..i + 3].copy_from_slice(group);
                edits.push(edited);
            }
        }
        edits
    }

    /// Checks if the data is valid one group at a time.
    fn is_each_group_valid(data: &[u8]) -> bool {
        data.len() % 3 != 1
            && data.chunks(3).all(|group: &[u8]| match group {
                [c, d, e] => group_sum(&[*c, *d, *e]) <= u16::MAX as u32,
                [c, d] => last_sum(&[*c, *d]) <= u8::MAX as u32,
                _ => false,
            })
    }

    #[test]
    fn rejects_an_invalid_group_in_any_chunk() {
        // Multi-chunk valid data with an invalid char or overflowing group.
        // It is in the first, second, or last chunk.
        let mut data: Vec<u8> = vec![b'0'; 2400];
        assert!(is_valid(&data));
        for i in [0, 47, 48, 1151, 1152, 2303, 2304, 2399] {
            data[i] = b'a';
            assert!(!is_valid(&data), "invalid char at i={i}");
            data[i] = b'0';
        }
        for start in [0, 1149, 1152, 2301, 2304, 2397] {
            data[start..start + 3].copy_from_slice(b"GGW");
            assert!(!is_valid(&data), "overflow group at start={start}");
            data[start..start + 3].copy_from_slice(b"000");
        }
        // An invalid length fails immediately even on long data.
        data.push(b'0');
        assert!(!is_valid(&data));
    }
}
