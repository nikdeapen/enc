/// The bit of each high nibble, with no bit for the non-ASCII high nibbles.
///
/// # Note
/// - A set of chars is the bits of their high nibbles, by low nibble.
/// - A char is in a set if the bits of its low nibble have the bit of its high nibble.
pub(crate) const HIGH_NIBBLE_BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0];

/// Adds the ASCII char `c` to the `low_bits`, the bits of the high nibbles of a set of chars by low nibble.
#[cfg(any(feature = "base-32", feature = "base-64"))]
#[inline(always)]
pub(crate) const fn add_char(low_bits: &mut [u8; 16], c: u8) {
    debug_assert!(c.is_ascii());

    low_bits[(c & 0x0F) as usize] |= 1 << (c >> 4);
}

#[cfg(test)]
#[cfg(any(feature = "base-32", feature = "base-64"))]
mod tests {
    use crate::data::util::nibble_bits::{HIGH_NIBBLE_BITS, add_char};

    #[test]
    fn fn_add_char() {
        let chars: &[u8] = b"\0 09AZaz~\x7F";
        let mut low_bits: [u8; 16] = [0; 16];
        for c in chars {
            add_char(&mut low_bits, *c);
        }
        for c in 0u8..=255 {
            let has: bool =
                low_bits[(c & 0x0F) as usize] & HIGH_NIBBLE_BITS[(c >> 4) as usize] != 0;
            assert_eq!(has, chars.contains(&c), "c={c:#04X}");
        }
    }
}
