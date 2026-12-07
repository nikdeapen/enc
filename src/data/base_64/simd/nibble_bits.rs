use crate::base_64::Base64;

/// The bits of the high nibbles of the letters & digits, by low nibble.
///
/// # Note
/// - A char is valid if the bits of its low nibble have the bit of its high nibble from `HIGH_NIBBLE_BITS`.
/// - The bits of the 63rd & 64th chars are added by `low_nibble_bits`.
const ALPHANUMERIC_BITS: [u8; 16] = alphanumeric_bits();

/// The bit of each high nibble, with no bit for the non-ASCII high nibbles.
pub(crate) const HIGH_NIBBLE_BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0];

/// Creates the `ALPHANUMERIC_BITS`.
const fn alphanumeric_bits() -> [u8; 16] {
    let mut bits: [u8; 16] = [0; 16];
    let mut c: u8 = 0;
    while c < 0x80 {
        if c.is_ascii_alphanumeric() {
            bits[(c & 0x0F) as usize] |= 1 << (c >> 4);
        }
        c += 1;
    }
    bits
}

/// Gets the bits of the high nibbles of the 64 chars of the `base_64` config, by low nibble.
#[inline(always)]
pub(crate) const fn low_nibble_bits(base_64: &Base64) -> [u8; 16] {
    let mut bits: [u8; 16] = ALPHANUMERIC_BITS;
    let (v63, v64): (u8, u8) = (base_64.v63(), base_64.v64());
    bits[(v63 & 0x0F) as usize] |= 1 << (v63 >> 4);
    bits[(v64 & 0x0F) as usize] |= 1 << (v64 >> 4);
    bits
}

#[cfg(test)]
mod tests {
    use crate::base_64::Base64;
    use crate::data::base_64::simd::nibble_bits::{HIGH_NIBBLE_BITS, low_nibble_bits};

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
