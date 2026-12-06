use crate::Error::{InsufficientTargetSpace, IntegerOverflow};
#[cfg(feature = "alloc")]
use crate::StringEncoder;
#[cfg(feature = "alloc")]
use crate::data::util::encode_to_string_unchecked;
use crate::{Encoder, Error};
#[cfg(feature = "alloc")]
use alloc::string::String;

/// Responsible for encoding data in the hexadecimal format.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct HexEncoder {
    upper: bool,
}

impl HexEncoder {
    //! Constants

    /// The lowercase hex chars.
    pub(in crate::data::hex) const LOWER_CHARS: &'static [u8; 16] = b"0123456789abcdef";

    /// The uppercase hex chars.
    pub(in crate::data::hex) const UPPER_CHARS: &'static [u8; 16] = b"0123456789ABCDEF";
}

impl HexEncoder {
    //! Special Encoders

    /// The lowercase hex encoder.
    pub const LOWER: Self = Self { upper: false };

    /// The uppercase hex encoder.
    pub const UPPER: Self = Self { upper: true };
}

impl HexEncoder {
    //! Encoding

    /// Gets the hex chars.
    #[inline(always)]
    const fn chars(self) -> &'static [u8; 16] {
        if self.upper {
            Self::UPPER_CHARS
        } else {
            Self::LOWER_CHARS
        }
    }

    /// Encodes `b` as two hex bytes.
    #[inline(always)]
    pub const fn encode_bytes(self, b: u8) -> (u8, u8) {
        let hex: &[u8; 16] = self.chars();
        (hex[(b as usize) >> 4], hex[(b as usize) & 0xF])
    }

    /// Encodes `b` as two hex chars.
    #[inline(always)]
    pub const fn encode_chars(self, b: u8) -> (char, char) {
        let (a, b) = self.encode_bytes(b);
        (a as char, b as char)
    }
}

impl Encoder for HexEncoder {
    fn encoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        data.len().checked_mul(2).ok_or(IntegerOverflow)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        let encoded_len: usize = self.encoded_len(data)?;
        if encoded_len > target.len() {
            Err(InsufficientTargetSpace)
        } else {
            let target: &mut [u8] = &mut target[..encoded_len];
            for (d, t) in data.iter().zip(target.as_chunks_mut::<2>().0.iter_mut()) {
                let (a, b) = self.encode_bytes(*d);
                t[0] = a;
                t[1] = b;
            }
            Ok(encoded_len)
        }
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for HexEncoder {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> Result<usize, Error> {
        unsafe { encode_to_string_unchecked(self, data, target) }
    }
}

#[cfg(test)]
#[cfg(feature = "dev")]
mod tests {
    use crate::Encoder;
    use crate::hex::HexEncoder;
    use crate::test::test_string_encoder;

    #[test]
    fn compare() {
        assert_eq!(HexEncoder::LOWER, HexEncoder::LOWER);
        assert_eq!(HexEncoder::UPPER, HexEncoder::UPPER);
        assert_ne!(HexEncoder::LOWER, HexEncoder::UPPER);
        assert!(HexEncoder::LOWER < HexEncoder::UPPER);
    }

    #[test]
    fn encode_bytes_encode_chars() {
        #[allow(clippy::type_complexity)]
        let cases: &[(u8, (u8, u8), (u8, u8))] = &[
            (0x00, (b'0', b'0'), (b'0', b'0')),
            (0xFF, (b'f', b'f'), (b'F', b'F')),
            (0xAB, (b'a', b'b'), (b'A', b'B')),
            (0x09, (b'0', b'9'), (b'0', b'9')),
            (0xF0, (b'f', b'0'), (b'F', b'0')),
        ];
        for (input, lower_expected, upper_expected) in cases {
            assert_eq!(HexEncoder::LOWER.encode_bytes(*input), *lower_expected);
            assert_eq!(HexEncoder::UPPER.encode_bytes(*input), *upper_expected);
            let (lh, ll) = *lower_expected;
            assert_eq!(
                HexEncoder::LOWER.encode_chars(*input),
                (lh as char, ll as char)
            );
            let (uh, ul) = *upper_expected;
            assert_eq!(
                HexEncoder::UPPER.encode_chars(*input),
                (uh as char, ul as char)
            );
        }
    }

    #[test]
    fn encode_insufficient_space() {
        let mut target: Vec<u8> = vec![0u8; 1];
        assert!(matches!(
            HexEncoder::LOWER.encode_to_slice(b"\xFF", &mut target),
            Err(crate::Error::InsufficientTargetSpace)
        ));
    }

    #[test]
    fn encode() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"\x01\x23\x45\x67\x89", "0123456789"),
            (b"\x10\x32\x54\x76\x98", "1032547698"),
            (b"\xAB\xCD\xEF", "abcdef"),
            (b"\xBA\xDC\xFE", "badcfe"),
        ];
        test_string_encoder(&HexEncoder::LOWER, test_cases);

        let test_cases: Vec<(&[u8], String)> = test_cases
            .iter()
            .map(|t| (t.0, t.1.to_ascii_uppercase()))
            .collect();
        test_string_encoder(&HexEncoder::UPPER, test_cases.as_slice());
    }
}
