//! Serde support for data as standard base-62.
//!
//! # Note
//! - It is used with `#[serde(with = "enc::base_62::serde")]`.
//! - The standard alphabet has the digits, then the uppercase and lowercase letters.
//! - A format that isn't human-readable gets the bytes.
//! - The time to decode grows with the square of the length of the string, even for a `[u8; 32]`.
//! - So limit the length of untrusted input.

use crate::base_62::Base62;
use ::serde::{Deserializer, Serializer};
use alloc::vec::Vec;

/// Serializes the `data` as standard base-62.
///
/// A format that isn't human-readable gets the bytes.
///
/// # Errors
/// - Any error of the `serializer`.
pub fn serialize<T, S>(data: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: AsRef<[u8]> + ?Sized,
    S: Serializer,
{
    crate::serde::serialize(&Base62::STANDARD, data, serializer)
}

/// Deserializes data from standard base-62.
///
/// A format that isn't human-readable gives the bytes.
///
/// # Errors
/// - If the string is invalid, with the reason of `validate`.
/// - If the data is the wrong length for `T`, like 31 bytes for a `[u8; 32]`.
/// - Any error of the `deserializer`.
pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: TryFrom<Vec<u8>>,
    D: Deserializer<'de>,
{
    crate::serde::deserialize(&Base62::STANDARD, deserializer)
}

#[cfg(test)]
mod tests {
    use crate::base_62::serde::{deserialize, serialize};
    use ::serde::de::{Deserialize, Deserializer};
    use ::serde::ser::{Serialize, Serializer};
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
    fn serialize_deserialize() {
        let data: &[u8] = b"\x00Hello, World!";
        assert_tokens(
            &Bytes { data: data.into() }.readable(),
            &[Token::Str("01wJfrzvdbtXUOlUjUf")],
        );
        assert_tokens(
            &Bytes { data: data.into() }.compact(),
            &[Token::Bytes(data)],
        );
    }
}
