//! Serde support for data as percent encoding of every byte but the unreserved chars of RFC 3986.
//!
//! # Note
//! - It is used with `#[serde(with = "enc::percent::serde")]`.
//! - Decoding accepts any valid escape, in either case.
//! - A format that isn't human-readable gets the bytes.

use crate::percent::Percent;
use ::serde::{Deserializer, Serializer};
use alloc::vec::Vec;

/// Serializes the data as percent encoding of every byte but the unreserved chars of RFC 3986.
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
    crate::serde::serialize(&Percent::UNRESERVED, data, serializer)
}

/// Deserializes data from percent encoding of every byte but the unreserved chars of RFC 3986.
///
/// # Errors
/// - If the string is invalid. The error has the reason of [Percent::validate].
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
    crate::serde::deserialize(&Percent::UNRESERVED, deserializer)
}

#[cfg(test)]
mod tests {
    use crate::percent::serde::{deserialize, serialize};
    use ::serde::de::{Deserialize, Deserializer};
    use ::serde::ser::{Serialize, Serializer};
    use serde_test::{Configure, Token, assert_tokens};

    /// Bytes that serialize with this module.
    #[derive(Clone, PartialEq, Debug)]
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
            deserialize(deserializer).map(|data| Bytes { data })
        }
    }

    #[test]
    fn serialize_deserialize() {
        let data: &[u8] = b"\x00Hello, World!";
        let bytes: Bytes = Bytes {
            data: data.to_vec(),
        };
        assert_tokens(
            &bytes.clone().readable(),
            &[Token::Str("%00Hello%2C%20World%21")],
        );
        assert_tokens(&bytes.compact(), &[Token::Bytes(data)]);
    }
}
