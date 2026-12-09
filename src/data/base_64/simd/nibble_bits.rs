use crate::base_64::Base64;
use crate::data::util::{add_char, check_char_blocks};

/// The bits of the high nibbles of the letters & digits, by low nibble.
///
/// # Note
/// - The bits of the 63rd & 64th chars are added by `low_nibble_bits`.
const ALPHANUMERIC_BITS: [u8; 16] = alphanumeric_bits();

/// Creates the `ALPHANUMERIC_BITS`.
const fn alphanumeric_bits() -> [u8; 16] {
    let mut bits: [u8; 16] = [0; 16];
    let mut c: u8 = 0;
    while c < 0x80 {
        if c.is_ascii_alphanumeric() {
            add_char(&mut bits, c);
        }
        c += 1;
    }
    bits
}

/// Checks if the full 64-byte blocks of the `data` are chars of the `base_64` config.
///
/// Returns the number of `data` bytes checked, or `None` if a block has an invalid char.
#[inline]
pub(crate) fn validate_blocks(base_64: &Base64, data: &[u8]) -> Option<usize> {
    check_char_blocks(&low_nibble_bits(base_64), data)
}

/// Gets the bits of the high nibbles of the 64 chars of the `base_64` config, by low nibble.
#[inline(always)]
const fn low_nibble_bits(base_64: &Base64) -> [u8; 16] {
    let mut bits: [u8; 16] = ALPHANUMERIC_BITS;
    add_char(&mut bits, base_64.v63());
    add_char(&mut bits, base_64.v64());
    bits
}

#[cfg(test)]
mod tests {
    use crate::base_64::Base64;
    use crate::data::base_64::simd::nibble_bits::low_nibble_bits;
    use crate::data::util::HIGH_NIBBLE_BITS;

    #[test]
    fn fn_low_nibble_bits() {
        // The 63rd & 64th chars are in rows with & without letters & digits.
        let configs: [Base64; 4] = [
            Base64::STANDARD,
            Base64::URL_SAFE,
            Base64::new(b'!', b'@', Some(b'#')).unwrap(),
            Base64::new(b':', b'~', None).unwrap(),
        ];
        for base_64 in configs {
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
