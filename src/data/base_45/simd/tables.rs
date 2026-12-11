use crate::data::base_45::encode::CHARS;

/// The values plus 1 of the chars from ` ` to `_`, or `0` for a char that isn't a base-45 char.
///
/// # Note
/// - Every base-45 char is in the range, & a lookup out of the range is also `0`.
/// - A `0` for an invalid char decodes to `0` like the scalar decoder, after a saturating subtract of 1.
pub(crate) static VALUES: [u8; 64] = values();

/// Creates the `VALUES`.
const fn values() -> [u8; 64] {
    let mut values: [u8; 64] = [0; 64];
    let mut i: usize = 0;
    while i < CHARS.len() {
        values[(CHARS[i] - b' ') as usize] = i as u8 + 1;
        i += 1;
    }
    values
}

#[cfg(test)]
mod tests {
    use crate::data::base_45::encode::CHARS;
    use crate::data::base_45::simd::tables::VALUES;

    #[test]
    fn values() {
        for c in 0u8..=255 {
            let expected: u8 = CHARS
                .iter()
                .position(|x| *x == c)
                .map_or(0, |v| v as u8 + 1);
            let value: u8 = c
                .checked_sub(b' ')
                .and_then(|i| VALUES.get(i as usize))
                .map_or(0, |v| *v);
            assert_eq!(value, expected, "c={c:#04X}");
        }
    }
}
