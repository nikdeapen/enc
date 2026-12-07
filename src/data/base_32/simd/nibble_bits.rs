use crate::base_32::{Alphabet, Base32, Case};

/// The bit of each high nibble, with no bit for the non-ASCII high nibbles.
///
/// # Note
/// - A char is valid if the bits of its low nibble have the bit of its high nibble.
pub(crate) const HIGH_NIBBLE_BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0];

/// The bits of the standard chars in either case, by low nibble.
static STANDARD_BITS: [u8; 16] = low_bits(Alphabet::Standard, &[Case::Upper, Case::Lower]);

/// The bits of the extended hex chars in either case, by low nibble.
static HEX_BITS: [u8; 16] = low_bits(Alphabet::Hex, &[Case::Upper, Case::Lower]);

/// The bits of the uppercase standard chars, by low nibble.
static STANDARD_UPPER_BITS: [u8; 16] = low_bits(Alphabet::Standard, &[Case::Upper]);

/// The bits of the lowercase standard chars, by low nibble.
static STANDARD_LOWER_BITS: [u8; 16] = low_bits(Alphabet::Standard, &[Case::Lower]);

/// The bits of the uppercase extended hex chars, by low nibble.
static HEX_UPPER_BITS: [u8; 16] = low_bits(Alphabet::Hex, &[Case::Upper]);

/// The bits of the lowercase extended hex chars, by low nibble.
static HEX_LOWER_BITS: [u8; 16] = low_bits(Alphabet::Hex, &[Case::Lower]);

/// Creates the bits of the high nibbles of the chars of the `alphabet` in the `cases`, by low nibble.
const fn low_bits(alphabet: Alphabet, cases: &[Case]) -> [u8; 16] {
    let mut bits: [u8; 16] = [0; 16];
    let mut i: usize = 0;
    while i < cases.len() * 32 {
        let c: u8 = alphabet.chars(cases[i / 32])[i % 32];
        bits[(c & 0x0F) as usize] |= 1 << (c >> 4);
        i += 1;
    }
    bits
}

/// Gets the bits of the high nibbles of the chars of the `base_32` config in either case, by low nibble.
#[inline(always)]
pub(crate) fn valid_low_bits(base_32: &Base32) -> &'static [u8; 16] {
    match base_32.alphabet() {
        Alphabet::Standard => &STANDARD_BITS,
        Alphabet::Hex => &HEX_BITS,
    }
}

/// Gets the bits of the high nibbles of the chars of the `base_32` config in its case, by low nibble.
#[inline(always)]
pub(crate) fn canonical_low_bits(base_32: &Base32) -> &'static [u8; 16] {
    match (base_32.alphabet(), base_32.case()) {
        (Alphabet::Standard, Case::Upper) => &STANDARD_UPPER_BITS,
        (Alphabet::Standard, Case::Lower) => &STANDARD_LOWER_BITS,
        (Alphabet::Hex, Case::Upper) => &HEX_UPPER_BITS,
        (Alphabet::Hex, Case::Lower) => &HEX_LOWER_BITS,
    }
}

#[cfg(test)]
mod tests {
    use crate::base_32::{Alphabet, Base32, Case};
    use crate::data::base_32::simd::nibble_bits::{
        HIGH_NIBBLE_BITS, canonical_low_bits, valid_low_bits,
    };

    /// Checks if `c` is in the `low_bits`.
    fn has_char(low_bits: &[u8; 16], c: u8) -> bool {
        low_bits[(c & 0x0F) as usize] & HIGH_NIBBLE_BITS[(c >> 4) as usize] != 0
    }

    #[test]
    fn fn_valid_low_bits_canonical_low_bits() {
        for alphabet in [Alphabet::Standard, Alphabet::Hex] {
            for case in [Case::Upper, Case::Lower] {
                let base_32: Base32 = Base32::new(alphabet, case, None).unwrap();
                for c in 0u8..=255 {
                    assert_eq!(
                        has_char(valid_low_bits(&base_32), c),
                        base_32.is_char(c),
                        "base_32={base_32:?} c={c:#04X}"
                    );
                    assert_eq!(
                        has_char(canonical_low_bits(&base_32), c),
                        base_32.is_canonical_char(c),
                        "base_32={base_32:?} c={c:#04X}"
                    );
                }
            }
        }
    }
}
