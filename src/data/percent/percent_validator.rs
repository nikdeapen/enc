use crate::Validator;
use crate::hex::Hex;
use crate::percent::SpecialSet;
use crate::percent::prefix_is_encoded::prefix_is_encoded;

/// Responsible for validating percent encoded data.
///
/// # Case
/// The encoded bytes can be in either case for `is_valid`.
///
/// They must be uppercase for `is_canonical`, like the default encoding & RFC 3986.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
pub struct PercentValidator {
    encoding_not_needed: SpecialSet,
}

impl PercentValidator {
    //! Construction

    /// Creates a new percent validator.
    pub const fn new(encoding_not_needed: SpecialSet) -> Self {
        Self {
            encoding_not_needed,
        }
    }
}

impl<S: Into<SpecialSet>> From<S> for PercentValidator {
    fn from(encoding_not_needed: S) -> Self {
        Self::new(encoding_not_needed.into())
    }
}

impl PercentValidator {
    //! Validation

    /// Checks if `c` needs encoding.
    #[inline(always)]
    fn needs_encoding(&self, c: u8) -> bool {
        !c.is_ascii_alphanumeric() && !self.encoding_not_needed.contains(c)
    }

    /// Checks if the prefix of the `data` is an uppercase encoded byte that needs encoding.
    ///
    /// # Note
    /// - The first byte of the `data` must be the `%` symbol.
    #[inline(always)]
    fn prefix_is_canonical(&self, data: &[u8]) -> bool {
        debug_assert_eq!(data.first(), Some(&b'%'));

        match *data {
            [_, a, b, ..] => {
                Hex::UPPER.is_canonical([a, b])
                    && self.needs_encoding(Hex::UPPER.decode_byte([a, b]))
            }
            _ => false,
        }
    }
}

impl Validator for PercentValidator {
    fn is_valid(&self, data: &[u8]) -> bool {
        let mut i: usize = 0;
        while i < data.len() {
            let c: u8 = data[i];
            if !c.is_ascii_alphanumeric() {
                if c == b'%' {
                    if !prefix_is_encoded(&data[i..]) {
                        return false;
                    }
                    i += 3;
                    continue;
                } else if !self.encoding_not_needed.contains(c) {
                    return false;
                }
            }
            i += 1;
        }
        true
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        let mut i: usize = 0;
        while i < data.len() {
            let c: u8 = data[i];
            if c == b'%' {
                if !self.prefix_is_canonical(&data[i..]) {
                    return false;
                }
                i += 3;
            } else if self.needs_encoding(c) {
                return false;
            } else {
                i += 1;
            }
        }
        true
    }
}

#[cfg(test)]
#[cfg(feature = "dev")]
mod tests {
    use crate::percent::{PercentEncoder, PercentValidator};
    use crate::test::test_validator;
    use crate::{Encoder, Validator};

    #[test]
    fn is_valid() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("%", false),
            ("%0", false),
            ("%0x", false),
            ("%x0", false),
            ("%09", true),
            ("%90", true),
            ("%aA", true),
            ("%Aa", true),
            ("+-.", true),
            ("!", false),
            ("~", false),
            (" ", false),
            ("你好", false),
        ];
        let validator: PercentValidator = "+-.".into();
        test_validator(&validator, test_cases);
    }

    #[test]
    fn is_canonical() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("%", false),
            ("%2", false),
            ("%20", true),
            ("%AA", true),
            ("%aA", false),
            ("%Aa", false),
            ("%e4%BD%A0", false),
            ("%E4%BD%A0", true),
            ("%41", false),
            ("%2B", false),
            ("%25", true),
            ("azAZ09+-.", true),
            ("!", false),
            (" ", false),
            ("你好", false),
        ];
        let validator: PercentValidator = "+-.".into();
        for (data, expected) in test_cases {
            let result: bool = validator.is_canonical(data.as_bytes());
            assert_eq!(result, *expected, "data={data:?}");
        }
    }

    #[test]
    fn encoding_is_canonical() {
        let encoder: PercentEncoder = "+-.".into();
        let validator: PercentValidator = "+-.".into();
        for b in 0u8..=255 {
            let mut encoded: [u8; 3] = [0; 3];
            let len: usize = encoder.encode_to_slice(&[b], &mut encoded).unwrap();
            assert!(validator.is_canonical(&encoded[..len]), "b={b:#04X}");
        }
    }
}
