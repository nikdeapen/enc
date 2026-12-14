//! Serde support for data as encoded strings.
//!
//! The functions code with any config.
//!
//! The formats with a common config have a `serde` module, like `enc::hex::serde`.
//!
//! A `serde` module is used with `#[serde(with = "...")]`.
//!
//! # Formats
//! - A human-readable format, like JSON, gets the encoded string.
//! - Any other format, like bincode, gets the bytes.
//!
//! # Examples
//! ```
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Key {
//!     #[serde(with = "enc::hex::serde")]
//!     id: [u8; 32],
//!
//!     #[serde(with = "url_safe")]
//!     secret: Vec<u8>,
//! }
//!
//! mod url_safe {
//!     use enc::base_64::Base64;
//!     use serde::{Deserializer, Serializer};
//!
//!     pub fn serialize<S: Serializer>(data: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
//!         enc::serde::serialize(&Base64::URL_SAFE, data, serializer)
//!     }
//!
//!     pub fn deserialize<'de, D: Deserializer<'de>>(
//!         deserializer: D,
//!     ) -> Result<Vec<u8>, D::Error> {
//!         enc::serde::deserialize(&Base64::URL_SAFE, deserializer)
//!     }
//! }
//! ```

use crate::{Decoder, StringEncoder, Validator};
use ::serde::de::{Error as _, SeqAccess, Visitor};
use ::serde::{Deserializer, Serializer};
use alloc::vec::Vec;
use core::fmt::Formatter;

/// The most bytes reserved for a sequence before its bytes are read.
///
/// This keeps a wrong size hint from reserving too much.
const MAX_RESERVED: usize = 4096;

/// Serializes the `data` as a string encoded with the `coder`.
///
/// A format that isn't human-readable gets the bytes.
///
/// # Errors
/// - Any error of the `serializer`.
pub fn serialize<C, T, S>(coder: &C, data: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    C: StringEncoder + ?Sized,
    T: AsRef<[u8]> + ?Sized,
    S: Serializer,
{
    let data: &[u8] = data.as_ref();
    if serializer.is_human_readable() {
        serializer.serialize_str(&coder.encode_as_string(data))
    } else {
        serializer.serialize_bytes(data)
    }
}

/// Deserializes data from a string encoded with the `coder`.
///
/// A format that isn't human-readable gives the bytes.
///
/// # Errors
/// - If the string is invalid for the `coder`, with the reason of `validate`.
/// - If the data is the wrong length for `T`, like 31 bytes for a `[u8; 32]`.
/// - Any error of the `deserializer`.
pub fn deserialize<'de, C, T, D>(coder: &C, deserializer: D) -> Result<T, D::Error>
where
    C: Decoder + Validator + ?Sized,
    T: TryFrom<Vec<u8>>,
    D: Deserializer<'de>,
{
    let data: Vec<u8> = if deserializer.is_human_readable() {
        deserializer.deserialize_str(EncodedVisitor { coder })?
    } else {
        deserializer.deserialize_bytes(BytesVisitor)?
    };
    let len: usize = data.len();
    T::try_from(data).map_err(|_| D::Error::invalid_length(len, &"the length of the type"))
}

/// Responsible for decoding a string encoded with the `coder`.
struct EncodedVisitor<'a, C: ?Sized> {
    coder: &'a C,
}

impl<C> Visitor<'_> for EncodedVisitor<'_, C>
where
    C: Decoder + Validator + ?Sized,
{
    type Value = Vec<u8>;

    fn expecting(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.write_str("an encoded string")
    }

    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
    where
        E: ::serde::de::Error,
    {
        self.visit_bytes(v.as_bytes())
    }

    fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
    where
        E: ::serde::de::Error,
    {
        self.coder.validate(v).map_err(E::custom)?;
        self.coder.decode_as_vec(v).map_err(E::custom)
    }
}

/// Responsible for collecting bytes.
struct BytesVisitor;

impl<'de> Visitor<'de> for BytesVisitor {
    type Value = Vec<u8>;

    fn expecting(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.write_str("bytes")
    }

    fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
    where
        E: ::serde::de::Error,
    {
        Ok(v.to_vec())
    }

    fn visit_byte_buf<E>(self, v: Vec<u8>) -> Result<Self::Value, E>
    where
        E: ::serde::de::Error,
    {
        Ok(v)
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let reserved: usize = seq.size_hint().unwrap_or(0).min(MAX_RESERVED);
        let mut data: Vec<u8> = Vec::with_capacity(reserved);
        while let Some(b) = seq.next_element::<u8>()? {
            data.push(b);
        }
        Ok(data)
    }
}

#[cfg(all(test, feature = "hex"))]
mod tests {
    use crate::hex::Hex;
    use ::serde::de::{Deserialize, Deserializer};
    use ::serde::ser::{Serialize, Serializer};
    use serde_test::{Configure, Token, assert_de_tokens_error, assert_tokens};

    /// Bytes that serialize as uppercase hex with the generic functions.
    #[derive(PartialEq, Debug)]
    struct UpperHex(Vec<u8>);

    impl Serialize for UpperHex {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            crate::serde::serialize(&Hex::UPPER, &self.0, serializer)
        }
    }

    impl<'de> Deserialize<'de> for UpperHex {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            crate::serde::deserialize(&Hex::UPPER, deserializer).map(UpperHex)
        }
    }

    /// An array that serializes as uppercase hex with the generic functions.
    #[derive(PartialEq, Debug)]
    struct UpperHexArray([u8; 2]);

    impl<'de> Deserialize<'de> for UpperHexArray {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            crate::serde::deserialize(&Hex::UPPER, deserializer).map(UpperHexArray)
        }
    }

    #[test]
    fn readable() {
        assert_tokens(
            &UpperHex(vec![0xAB, 0x01]).readable(),
            &[Token::Str("AB01")],
        );
        assert_tokens(&UpperHex(vec![]).readable(), &[Token::Str("")]);
        // Decoding accepts either case, like the decoder.
        serde_test::assert_de_tokens(&UpperHex(vec![0xAB]).readable(), &[Token::Str("ab")]);
        serde_test::assert_de_tokens(&UpperHex(vec![0xAB]).readable(), &[Token::Bytes(b"AB")]);
    }

    #[test]
    fn compact() {
        assert_tokens(
            &UpperHex(vec![0xAB, 0x01]).compact(),
            &[Token::Bytes(&[0xAB, 0x01])],
        );
        serde_test::assert_de_tokens(
            &UpperHex(vec![0xAB, 0x01]).compact(),
            &[Token::ByteBuf(&[0xAB, 0x01])],
        );
        let tokens: &[Token] = &[
            Token::Seq { len: Some(2) },
            Token::U8(0xAB),
            Token::U8(1),
            Token::SeqEnd,
        ];
        serde_test::assert_de_tokens(&UpperHex(vec![0xAB, 0x01]).compact(), tokens);
    }

    #[test]
    fn invalid() {
        assert_de_tokens_error::<serde_test::Readable<UpperHex>>(
            &[Token::Str("AZ")],
            "invalid encoded data at index 1: invalid char 'Z'",
        );
        assert_de_tokens_error::<serde_test::Readable<UpperHex>>(
            &[Token::Str("ABC")],
            "invalid encoded data: invalid number of chars: 3 (must be even)",
        );
        assert_de_tokens_error::<serde_test::Readable<UpperHex>>(
            &[Token::I32(1)],
            "invalid type: integer `1`, expected an encoded string",
        );
    }

    #[test]
    fn array() {
        serde_test::assert_de_tokens(
            &UpperHexArray([0xAB, 0x01]).readable(),
            &[Token::Str("AB01")],
        );
        assert_de_tokens_error::<serde_test::Readable<UpperHexArray>>(
            &[Token::Str("AB")],
            "invalid length 1, expected the length of the type",
        );
    }
}
