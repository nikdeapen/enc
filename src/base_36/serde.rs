//! Serde support for data as lowercase base-36.
//!
//! # Note
//! - It is used with `#[serde(with = "enc::base_36::serde")]`.
//! - Decoding accepts either case.
//! - A format that isn't human-readable gets the bytes.
//! - The time to decode grows with the square of the length of the string, even for a `[u8; 32]`.
//! - So limit the length of untrusted input.

use crate::base_36::Base36;
use ::serde::{Deserializer, Serializer};
use alloc::vec::Vec;

/// Serializes the data as lowercase base-36.
///
/// # Errors
/// - Any error of the `serializer`.
///
/// # Note
/// - A format that isn't human-readable gets the bytes.
pub fn serialize<T, S>(data: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: AsRef<[u8]> + ?Sized,
    S: Serializer,
{
    crate::serde::serialize(&Base36::LOWER, data, serializer)
}

/// Deserializes data from base-36 in either case.
///
/// # Errors
/// - If the string is invalid. The error has the reason of [Base36::validate].
/// - If the data is the wrong length for `T`. (ex: 31 bytes for a 32-byte array)
/// - Any error of the `deserializer`.
///
/// # Note
/// - A format that isn't human-readable gives the bytes.
pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: TryFrom<Vec<u8>>,
    D: Deserializer<'de>,
{
    crate::serde::deserialize(&Base36::LOWER, deserializer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::serde::de::Deserialize;
    use ::serde::ser::Serialize;
    use serde_test::{Configure, Token, assert_tokens};

    /// Bytes that serialize with this module.
    #[derive(PartialEq, Debug)]
    struct Bytes {
        data: Vec<u8>,
    }

    impl Serialize for Bytes {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serialize(&self.data, serializer)
        }
    }

    impl<'de> Deserialize<'de> for Bytes {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserialize(deserializer).map(|data: Vec<u8>| Bytes { data })
        }
    }

    #[test]
    fn serializes_as_text_and_as_bytes() {
        let data: &[u8] = b"\x00Hello, World!";
        assert_tokens(
            &Bytes { data: data.into() }.readable(),
            &[Token::Str("0fg3h7vqw7een6jwwnzmp")],
        );
        assert_tokens(
            &Bytes { data: data.into() }.compact(),
            &[Token::Bytes(data)],
        );
    }
}
