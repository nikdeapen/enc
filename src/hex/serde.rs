//! Serde support for data as lowercase hex, for `#[serde(with = "enc::hex::serde")]`.
//!
//! Decoding accepts either case.
//!
//! A format that isn't human-readable gets the bytes.

use crate::hex::Hex;
use ::serde::{Deserializer, Serializer};
use alloc::vec::Vec;

/// Serializes the `data` as lowercase hex, or as bytes for a format that isn't human-readable.
///
/// # Errors
/// - Any error of the `serializer`.
pub fn serialize<T, S>(data: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: AsRef<[u8]> + ?Sized,
    S: Serializer,
{
    crate::serde::serialize(&Hex::LOWER, data, serializer)
}

/// Deserializes data from hex in either case, or from bytes for a format that isn't human-readable.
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
    crate::serde::deserialize(&Hex::LOWER, deserializer)
}

#[cfg(test)]
mod tests {
    use crate::hex::Hex;
    use crate::hex::serde::{deserialize, serialize};
    use ::serde::de::{Deserialize, Deserializer};
    use ::serde::ser::{Serialize, Serializer};
    use serde_test::{Configure, Token, assert_tokens};

    /// Bytes that serialize with this module.
    #[derive(PartialEq, Debug)]
    struct Bytes(Vec<u8>);

    impl Serialize for Bytes {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serialize(&self.0, serializer)
        }
    }

    impl<'de> Deserialize<'de> for Bytes {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserialize(deserializer).map(Bytes)
        }
    }

    #[test]
    fn serialize_deserialize() {
        let data: &[u8] = b"\x00Hello, World!";
        let encoded: &'static str = String::leak(Hex::LOWER.encode_as_string(data));
        assert_tokens(&Bytes(data.to_vec()).readable(), &[Token::Str(encoded)]);
        assert_tokens(
            &Bytes(data.to_vec()).compact(),
            &[Token::Bytes(b"\x00Hello, World!")],
        );
    }
}
