use crate::base_64::Base64;
use crate::util::{ALPHANUMERIC_BITS, add_char, check_char_blocks};

/// Checks if the full 64-byte blocks of the `data` are chars of the `base_64` config.
///
/// Returns the number of `data` bytes checked, or `None` if a block has an invalid char.
#[inline]
pub(crate) fn valid_blocks(base_64: &Base64, data: &[u8]) -> Option<usize> {
    check_char_blocks(&low_nibble_bits(base_64), data)
}

/// Gets the bits of the high nibbles of the 64 chars of the `base_64` config, by low nibble.
#[inline(always)]
const fn low_nibble_bits(base_64: &Base64) -> [u8; 16] {
    let mut bits: [u8; 16] = ALPHANUMERIC_BITS;
    add_char(&mut bits, base_64.c63());
    add_char(&mut bits, base_64.c64());
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::HIGH_NIBBLE_BITS;

    #[test]
    fn sets_bits_for_only_the_chars_of_a_config() {
        // The 63rd and 64th chars are in rows with and without letters and digits.
        let test_cases: [Base64; 4] = [
            Base64::STANDARD,
            Base64::URL_SAFE,
            Base64::new(b'!', b'@', Some(b'#')).expect("the config is valid"),
            Base64::new(b':', b'~', None).expect("the config is valid"),
        ];
        for base_64 in test_cases {
            let low_bits: [u8; 16] = low_nibble_bits(&base_64);
            for c in 0u8..=255 {
                let bits: u8 = low_bits[(c & 0x0F) as usize] & HIGH_NIBBLE_BITS[(c >> 4) as usize];
                assert_eq!(
                    bits != 0,
                    base_64.is_char(c),
                    "base_64={base_64:?} c={c:#04X}"
                );
            }
        }
    }
}
