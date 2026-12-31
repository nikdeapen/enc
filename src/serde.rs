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
/// - If the string is invalid for the `coder`, with the reason of [Validator::validate].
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
    T::try_from(data)
        .map_err(|_: T::Error| D::Error::invalid_length(len, &"the length of the type"))
}

/// Responsible for decoding a string encoded with the `coder`.
///
/// # Note
/// - Serde buffers a flattened field and a tagged enum.
/// - A buffer is always human-readable, even when the format isn't.
/// - So the bytes of a binary format can end up here. They are the data itself.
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
        self.coder.validate(v.as_bytes()).map_err(E::custom)?;
        self.coder.decode_as_vec(v.as_bytes()).map_err(E::custom)
    }

    fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
    where
        E: ::serde::de::Error,
    {
        Ok(v.to_vec())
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
    use super::*;
    use crate::hex::Hex;
    use ::serde::{Deserialize, Serialize};
    use serde_test::{
        Configure, Readable, Token, assert_de_tokens, assert_de_tokens_error, assert_tokens,
    };

    /// Bytes that serialize as uppercase hex with the generic functions.
    #[derive(Eq, PartialEq, Debug)]
    struct UpperHex {
        data: Vec<u8>,
    }

    impl From<&[u8]> for UpperHex {
        fn from(data: &[u8]) -> Self {
            Self {
                data: data.to_vec(),
            }
        }
    }

    impl Serialize for UpperHex {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serialize(&Hex::UPPER, &self.data, serializer)
        }
    }

    impl<'de> Deserialize<'de> for UpperHex {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserialize(&Hex::UPPER, deserializer).map(|data: Vec<u8>| Self { data })
        }
    }

    /// An array that deserializes from uppercase hex with the generic functions.
    #[derive(Eq, PartialEq, Debug)]
    struct UpperHexArray {
        data: [u8; 2],
    }

    impl<'de> Deserialize<'de> for UpperHexArray {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserialize(&Hex::UPPER, deserializer).map(|data: [u8; 2]| Self { data })
        }
    }

    /// A type with a flattened field, which serde buffers.
    #[derive(Eq, PartialEq, Debug, Deserialize)]
    struct Flattened {
        #[serde(flatten)]
        variant: Variant,
    }

    /// An enum that serde buffers to find the variant.
    #[derive(Eq, PartialEq, Debug, Deserialize)]
    #[serde(untagged)]
    enum Variant {
        /// The only variant.
        Id { id: UpperHex },
    }

    #[test]
    fn codes_as_text_in_a_readable_format() {
        let test_cases: [(&[u8], &str); 2] = [(&[0xAB, 0x01], "AB01"), (&[], "")];
        for (data, encoded) in test_cases {
            assert_tokens(&UpperHex::from(data).readable(), &[Token::Str(encoded)]);
        }
        // Decoding accepts either case, like the decoder.
        let data: UpperHex = UpperHex::from([0xAB].as_slice());
        assert_de_tokens(&data.readable(), &[Token::Str("ab")]);
    }

    #[test]
    fn codes_as_bytes_in_a_binary_format() {
        let bytes: &[u8] = &[0xAB, 0x01];
        assert_tokens(&UpperHex::from(bytes).compact(), &[Token::Bytes(bytes)]);
        assert_de_tokens(&UpperHex::from(bytes).compact(), &[Token::ByteBuf(bytes)]);

        let tokens: &[Token] = &[
            Token::Seq { len: Some(2) },
            Token::U8(0xAB),
            Token::U8(1),
            Token::SeqEnd,
        ];
        assert_de_tokens(&UpperHex::from(bytes).compact(), tokens);
    }

    #[test]
    fn decodes_buffered_text_but_not_buffered_bytes() {
        // The bytes of the last case are also valid hex, but they are the data itself.
        let test_cases: [(Token, &[u8]); 4] = [
            (Token::Str("4869"), b"Hi"),
            (Token::Bytes(b"\xAB\x01"), b"\xAB\x01"),
            (Token::ByteBuf(b"\xAB\x01"), b"\xAB\x01"),
            (Token::Bytes(b"4869"), b"4869"),
        ];
        for (token, data) in test_cases {
            let id: UpperHex = UpperHex::from(data);
            let expected: Flattened = Flattened {
                variant: Variant::Id { id },
            };
            let tokens: [Token; 4] = [
                Token::Map { len: None },
                Token::Str("id"),
                token,
                Token::MapEnd,
            ];
            assert_de_tokens(&expected.compact(), &tokens);
        }
    }

    #[test]
    fn rejects_invalid_text() {
        let test_cases: [(Token, &str); 3] = [
            (
                Token::Str("AZ"),
                "invalid encoded data at index 1: invalid char 'Z'",
            ),
            (
                Token::Str("ABC"),
                "invalid encoded data: invalid number of chars: 3 (must be even)",
            ),
            (
                Token::I32(1),
                "invalid type: integer `1`, expected an encoded string",
            ),
        ];
        for (token, error) in test_cases {
            assert_de_tokens_error::<Readable<UpperHex>>(&[token], error);
        }
    }

    #[test]
    fn rejects_the_wrong_length_for_an_array() {
        let array: UpperHexArray = UpperHexArray { data: [0xAB, 0x01] };
        assert_de_tokens(&array.readable(), &[Token::Str("AB01")]);
        assert_de_tokens_error::<Readable<UpperHexArray>>(
            &[Token::Str("AB")],
            "invalid length 1, expected the length of the type",
        );
    }
}
