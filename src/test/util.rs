use crate::hex::Hex;
use alloc::string::String;

/// Converts the `data` to a human-readable hex string.
///
/// # Example
/// &[255, 255, 255] -> `FFFF:FF`
#[must_use]
pub fn hex(data: &[u8]) -> String {
    let mut s: String = String::with_capacity(data.len() * 3);

    for (i, b) in data.iter().enumerate() {
        if i != 0 && i % 2 == 0 {
            s.push(':');
        }
        let [a, b]: [u8; 2] = Hex::UPPER.encode_byte(*b);
        s.push(a as char);
        s.push(b as char);
    }

    s
}

#[cfg(test)]
mod tests {
    use crate::test::hex;

    #[test]
    fn fn_hex() {
        let test_cases: &[(&[u8], &str)] = &[
            (&[], ""),
            (&[0x01], "01"),
            (&[0x01, 0x23], "0123"),
            (&[0x01, 0x23, 0x45], "0123:45"),
            (&[0x01, 0x23, 0x45, 0x67], "0123:4567"),
        ];

        for (input, expected) in test_cases {
            let result: String = hex(input);
            assert_eq!(result.as_str(), *expected, "input={input:?}");
        }
    }
}
