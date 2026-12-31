use crate::base_32::Base32;
use crate::base_32::simd::{canonical_blocks, valid_blocks};
use crate::util::all;

/// Checks if every byte of the data is a char of the config in either case.
///
/// # Note
/// - The Crockford aliases and hyphen are valid too.
#[inline]
pub(super) fn is_chars(base_32: &Base32, data: &[u8]) -> bool {
    match valid_blocks(base_32, data) {
        Some(checked) => all(&data[checked..], |c: u8| base_32.is_char(c)),
        None => false,
    }
}

/// Checks if every byte of the data is a char of the config in its case.
#[inline]
pub(super) fn is_canonical_chars(base_32: &Base32, data: &[u8]) -> bool {
    match canonical_blocks(base_32, data) {
        Some(checked) => all(&data[checked..], |c: u8| base_32.is_canonical_char(c)),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Case;
    use crate::base_32::Alphabet;

    /// The configs to test, with every alphabet in both cases.
    const CONFIGS: [Base32; 8] = [
        Base32::STANDARD,
        Base32::HEX,
        Base32::CROCKFORD,
        Base32::new(Alphabet::ZBase32, Case::Upper, None).expect("the config is valid"),
        Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid"),
        Base32::new(Alphabet::Hex, Case::Lower, None).expect("the config is valid"),
        Base32::new(Alphabet::Crockford, Case::Lower, None).expect("the config is valid"),
        Base32::Z_BASE_32,
    ];

    #[test]
    fn checks_every_byte() {
        for base_32 in CONFIGS {
            let chars: &[u8; 32] = base_32.chars();
            // Lengths up to a few blocks, with each byte value at a few positions.
            for len in [0, 1, 15, 16, 63, 64, 65, 127, 128, 200] {
                let data: Vec<u8> = (0..len).map(|i: usize| chars[i % 32]).collect();
                assert!(is_chars(&base_32, &data), "base_32={base_32:?} len={len}");
                assert!(
                    is_canonical_chars(&base_32, &data),
                    "base_32={base_32:?} len={len}"
                );
                for i in [0, len / 2, len.saturating_sub(1)]
                    .into_iter()
                    .filter(|i: &usize| *i < len)
                {
                    assert_every_byte(&base_32, &data, i);
                }
            }
        }
    }

    /// Asserts that valid data with each byte value at an index is checked right.
    fn assert_every_byte(base_32: &Base32, data: &[u8], i: usize) {
        let len: usize = data.len();
        for b in 0u8..=255 {
            let mut data: Vec<u8> = data.to_vec();
            data[i] = b;
            assert_eq!(
                is_chars(base_32, &data),
                base_32.is_char(b),
                "base_32={base_32:?} len={len} i={i} b={b}"
            );
            assert_eq!(
                is_canonical_chars(base_32, &data),
                base_32.is_canonical_char(b),
                "base_32={base_32:?} len={len} i={i} b={b}"
            );
        }
    }
}
