use crate::data::util::radix_values;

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

#[cfg(test)]
mod tests {
    use crate::data::base_36::values::VALUES;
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
}
