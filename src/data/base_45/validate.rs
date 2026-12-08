use crate::data::base_45::decode::{group_sum, last_sum};

/// Checks if the `data` is valid: groups of 3 chars with values that fit in 2 bytes, & maybe 2 last chars with a value that fits in a byte.
#[inline]
pub(crate) fn is_valid(data: &[u8]) -> bool {
    let (groups, rest): (&[[u8; 3]], &[u8]) = data.as_chunks::<3>();
    let is_valid_rest: bool = match rest {
        [] => true,
        &[c, d] => last_sum(&[c, d]) <= u8::MAX as u32,
        _ => false,
    };
    // The blocks of groups are checked without a branch per group, & the checking stops at the first invalid block.
    is_valid_rest
        && groups.chunks(32).all(|groups| {
            let max: u32 = groups
                .iter()
                .fold(0, |max, group| max.max(group_sum(group)));
            max <= u16::MAX as u32
        })
}

#[cfg(test)]
mod tests {
    use crate::data::base_45::encode::CHARS;
    use crate::data::base_45::validate::is_valid;

    #[test]
    fn fn_is_valid() {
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
    fn is_valid_every_byte() {
        // Every byte value at a few positions of a few blocks of groups.
        for b in 0u8..=255 {
            let value: Option<usize> = CHARS.iter().position(|c| *c == b);
            for len in [3, 96, 99, 300] {
                for i in [0, len / 2, len - 1] {
                    // The last char of a group is worth 2025, so only the values up to 32 fit with zeros.
                    let valid: bool = value.is_some_and(|v| i % 3 != 2 || v <= 32);
                    let data: Vec<u8> = (0..len).map(|j| if i == j { b } else { b'0' }).collect();
                    assert_eq!(is_valid(&data), valid, "b={b:#04X} len={len} i={i}");
                }
            }
        }
    }
}
