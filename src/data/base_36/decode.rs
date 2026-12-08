use crate::data::util::{radix_values, scaled_len};

/// The values of the chars in either case, indexed by char, with `INVALID_DIGIT` for the other bytes.
pub(crate) static VALUES: [u8; 256] = values();

/// Creates the values of the lowercase chars, & then of the uppercase letters.
const fn values() -> [u8; 256] {
    let mut values: [u8; 256] = radix_values(b"0123456789abcdefghijklmnopqrstuvwxyz");
    let mut c: u8 = b'A';
    while c <= b'Z' {
        values[c as usize] = values[c.to_ascii_lowercase() as usize];
        c += 1;
    }
    values
}

/// Gets an upper bound of the number of bytes of `len` digits.
///
/// # Note
/// - A digit holds `log256(36) = 0.6462` bytes, so `0.647` bytes per digit is less than 1% more.
#[inline(always)]
pub(crate) const fn max_bytes(len: usize) -> usize {
    scaled_len(len, 647, 1000)
}

#[cfg(test)]
mod tests {
    use crate::data::base_36::decode::{VALUES, max_bytes};
    use crate::data::util::INVALID_DIGIT;

    #[test]
    fn values() {
        let chars: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        for c in 0u8..=255 {
            let expected: u8 = match chars.iter().position(|a| *a == c.to_ascii_lowercase()) {
                Some(value) => value as u8,
                None => INVALID_DIGIT,
            };
            assert_eq!(VALUES[c as usize], expected, "c={c:#04X}");
        }
    }

    #[test]
    fn fn_max_bytes() {
        // A digit holds `log256(36)` bytes, so `n` digits hold at most `ceil(n * log256(36))` bytes.
        for len in 0..=10_000 {
            let bytes: usize = (len as f64 * 36f64.log(256.0)).ceil() as usize;
            assert!(max_bytes(len) >= bytes, "len={len}");
        }
        for len in [5_900_000, u32::MAX as usize, usize::MAX] {
            let exact: u128 = (len as u128 * 647).div_ceil(1000);
            assert_eq!(max_bytes(len) as u128, exact, "len={len}");
        }
    }
}
