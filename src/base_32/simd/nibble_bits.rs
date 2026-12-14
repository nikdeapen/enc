use crate::Case;
use crate::base_32::{Alphabet, Base32};
use crate::util::{add_char, check_char_blocks};

/// The alphabets in the order of their declaration, so `alphabet as usize` indexes the tables.
const ALPHABETS: [Alphabet; 4] = [
    Alphabet::Standard,
    Alphabet::Hex,
    Alphabet::Crockford,
    Alphabet::ZBase32,
];

/// The bits of the chars that can be in valid data of each alphabet, by low nibble.
static VALID_BITS: [[u8; 16]; 4] = ALPHABETS_BITS[0];

/// The bits of the canonical chars of each alphabet in uppercase, by low nibble.
static UPPER_BITS: [[u8; 16]; 4] = ALPHABETS_BITS[1];

/// The bits of the canonical chars of each alphabet in lowercase, by low nibble.
static LOWER_BITS: [[u8; 16]; 4] = ALPHABETS_BITS[2];

/// The valid, uppercase and lowercase bits of each alphabet, which are computed once.
const ALPHABETS_BITS: [[[u8; 16]; 4]; 3] = {
    let mut bits: [[[u8; 16]; 4]; 3] = [[[0; 16]; 4]; 3];
    let mut i: usize = 0;
    while i < ALPHABETS.len() {
        let upper: Base32 = config(ALPHABETS[i], Case::Upper);
        bits[0][i] = low_bits(&upper, false);
        bits[1][i] = low_bits(&upper, true);
        bits[2][i] = low_bits(&config(ALPHABETS[i], Case::Lower), true);
        i += 1;
    }
    bits
};

/// Creates an unpadded config with the `alphabet` and the `case`.
const fn config(alphabet: Alphabet, case: Case) -> Base32 {
    let base_32: Base32 = match alphabet {
        Alphabet::Standard => Base32::STANDARD,
        Alphabet::Hex => Base32::HEX,
        Alphabet::Crockford => Base32::CROCKFORD,
        Alphabet::ZBase32 => Base32::Z_BASE_32,
    };
    base_32.with_case(case).without_padding()
}

/// Creates the bits of the high nibbles of the ASCII chars of the `base_32` config, by low nibble.
///
/// # Note
/// - The chars are the canonical chars if `canonical`, and otherwise all the chars of valid data.
const fn low_bits(base_32: &Base32, canonical: bool) -> [u8; 16] {
    let mut bits: [u8; 16] = [0; 16];
    let mut c: u8 = 0;
    while c < 0x80 {
        let has: bool = if canonical {
            base_32.is_canonical_char(c)
        } else {
            base_32.is_char(c)
        };
        if has {
            add_char(&mut bits, c);
        }
        c += 1;
    }
    bits
}

/// Checks if the full 64-byte blocks of the `data` are `base_32` chars in either case.
///
/// Returns the number of `data` bytes checked, or `None` if a block has an invalid char.
#[inline]
pub(crate) fn valid_blocks(base_32: &Base32, data: &[u8]) -> Option<usize> {
    check_char_blocks(valid_low_bits(base_32), data)
}

/// Checks if the full 64-byte blocks of the `data` are `base_32` chars in its case.
///
/// Returns the number of `data` bytes checked.
/// Returns `None` if a block has a char that isn't canonical.
#[inline]
pub(crate) fn canonical_blocks(base_32: &Base32, data: &[u8]) -> Option<usize> {
    check_char_blocks(canonical_low_bits(base_32), data)
}

/// Gets the index of the `alphabet` in the nibble bit tables.
#[inline(always)]
const fn alphabet_index(alphabet: Alphabet) -> usize {
    match alphabet {
        Alphabet::Standard => 0,
        Alphabet::Hex => 1,
        Alphabet::Crockford => 2,
        Alphabet::ZBase32 => 3,
    }
}

/// Gets the bits of the high nibbles of the chars of valid `base_32` data, by low nibble.
#[inline(always)]
fn valid_low_bits(base_32: &Base32) -> &'static [u8; 16] {
    &VALID_BITS[alphabet_index(base_32.alphabet())]
}

/// Gets the bits of the high nibbles of the `base_32` chars in its case, by low nibble.
#[inline(always)]
fn canonical_low_bits(base_32: &Base32) -> &'static [u8; 16] {
    let index: usize = alphabet_index(base_32.alphabet());
    match base_32.case() {
        Case::Upper => &UPPER_BITS[index],
        Case::Lower => &LOWER_BITS[index],
    }
}

#[cfg(test)]
mod tests {
    use crate::Case;
    use crate::base_32::simd::nibble_bits::{canonical_low_bits, valid_low_bits};
    use crate::base_32::{Alphabet, Base32};
    use crate::util::HIGH_NIBBLE_BITS;

    /// Checks if `c` is in the `low_bits`.
    fn is_char_in(low_bits: &[u8; 16], c: u8) -> bool {
        low_bits[(c & 0x0F) as usize] & HIGH_NIBBLE_BITS[(c >> 4) as usize] != 0
    }

    #[test]
    fn fn_valid_low_bits_canonical_low_bits() {
        for alphabet in [
            Alphabet::Standard,
            Alphabet::Hex,
            Alphabet::Crockford,
            Alphabet::ZBase32,
        ] {
            for case in [Case::Upper, Case::Lower] {
                assert_low_bits(&Base32::new(alphabet, case, None).unwrap());
            }
        }
    }

    /// Asserts that the low bits of the `base_32` config have the chars it checks.
    fn assert_low_bits(base_32: &Base32) {
        for c in 0u8..=255 {
            assert_eq!(
                is_char_in(valid_low_bits(base_32), c),
                base_32.is_char(c),
                "base_32={base_32:?} c={c:#04X}"
            );
            assert_eq!(
                is_char_in(canonical_low_bits(base_32), c),
                base_32.is_canonical_char(c),
                "base_32={base_32:?} c={c:#04X}"
            );
        }
    }
}
