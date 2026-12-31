use crate::base_64::Base64;
use crate::base_64::simd::valid_blocks;
use crate::util::all;

/// Checks if every byte of the `data` is a char of the `base_64` config.
#[inline]
pub(crate) fn is_chars(base_64: &Base64, data: &[u8]) -> bool {
    match valid_blocks(base_64, data) {
        Some(checked) => all(&data[checked..], |c| base_64.is_char(c)),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The configs to test.
    ///
    /// # Note
    /// - The 63rd and 64th chars are in rows with and without letters and digits.
    const CONFIGS: [Base64; 4] = [
        Base64::STANDARD,
        Base64::URL_SAFE,
        Base64::new(b'!', b'@', Some(b'#')).expect("the config is valid"),
        Base64::new(b':', b'~', None).expect("the config is valid"),
    ];

    /// Checks valid data with each byte value at an index.
    fn assert_every_byte_at(base_64: &Base64, data: &[u8], i: usize) {
        let len: usize = data.len();
        for b in 0u8..=255 {
            let mut data: Vec<u8> = data.to_vec();
            data[i] = b;
            let expected: bool = base_64.is_char(b);
            assert_eq!(
                is_chars(base_64, &data),
                expected,
                "base_64={base_64:?} len={len} i={i} b={b}"
            );
        }
    }

    #[test]
    fn checks_if_every_byte_is_a_char() {
        for base_64 in CONFIGS {
            let chars: [u8; 64] = base_64.chars();
            // Lengths up to a few blocks, with each byte value at a few positions.
            for len in [0, 1, 15, 16, 63, 64, 65, 127, 128, 200] {
                let data: Vec<u8> = (0..len).map(|i: usize| chars[i % 64]).collect();
                assert!(is_chars(&base_64, &data), "base_64={base_64:?} len={len}");
                for i in [0, len / 2, len.saturating_sub(1)]
                    .into_iter()
                    .filter(|i: &usize| *i < len)
                {
                    assert_every_byte_at(&base_64, &data, i);
                }
            }
        }
    }
}
