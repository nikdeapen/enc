//! Serde support for data as base-45 of RFC 9285.
//!
//! # Note
//! - It is used with `#[serde(with = "enc::base_45::serde")]`.
//! - A format that isn't human-readable gets the bytes.

use crate::base_45::Base45;
use ::serde::{Deserializer, Serializer};
use alloc::vec::Vec;

/// Serializes the data as base-45 of RFC 9285.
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
    crate::serde::serialize(&Base45, data, serializer)
}

/// Deserializes data from base-45 of RFC 9285.
///
/// # Errors
/// - If the string is invalid. The error has the reason of [Base45::validate].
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
    crate::serde::deserialize(&Base45, deserializer)
}

#[cfg(test)]
mod tests {
    use crate::base_45::serde::{deserialize, serialize};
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
            &[Token::Str("R10: C*VD1Q5I2B.KESTC")],
        );
        assert_tokens(
            &Bytes { data: data.into() }.compact(),
            &[Token::Bytes(data)],
        );
    }
}
