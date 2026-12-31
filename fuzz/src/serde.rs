use crate::Coder;
use core::fmt::{self, Display, Formatter};
use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::ser::{self, Serializer};
use serde::{forward_to_deserialize_any, ser::Impossible};

/// A minimal serde error used by the in-memory fuzz serializers and deserializers.
#[derive(Clone, Eq, PartialEq, Debug)]
struct SerdeError {
    message: String,
}

/// A human-readable serializer that only accepts strings.
struct ReadableSerializer;

/// A non-human-readable serializer that only accepts raw bytes.
struct CompactSerializer;

/// A human-readable deserializer that feeds a single string to the visitor.
struct ReadableStrDeserializer<'de> {
    text: &'de str,
}

/// How the [CompactDeserializer] presents raw bytes to the visitor.
#[must_use]
#[derive(Copy, Clone, Debug)]
enum CompactMode {
    /// With [Visitor::visit_bytes].
    Bytes,

    /// With [Visitor::visit_byte_buf].
    ByteBuf,

    /// With [Visitor::visit_seq], one `u8` at a time.
    Seq,
}

/// A non-human-readable deserializer that feeds raw bytes in different serde forms.
struct CompactDeserializer<'de> {
    bytes: &'de [u8],
    mode: CompactMode,
}

/// A sequence access over a byte slice.
struct ByteSeq<'de> {
    bytes: &'de [u8],
}

/// A deserializer for a single `u8` element inside a [ByteSeq].
struct U8Deserializer {
    byte: u8,
}

impl SerdeError {
    //! Construction

    /// Creates the [SerdeError].
    fn new(message: impl Display) -> Self {
        Self {
            message: message.to_string(),
        }
    }
}

impl Display for SerdeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SerdeError {}

impl ser::Error for SerdeError {
    fn custom<T: Display>(msg: T) -> Self {
        Self::new(msg)
    }
}

impl de::Error for SerdeError {
    fn custom<T: Display>(msg: T) -> Self {
        Self::new(msg)
    }
}

impl Serializer for ReadableSerializer {
    type Ok = String;
    type Error = SerdeError;
    type SerializeSeq = Impossible<String, SerdeError>;
    type SerializeTuple = Impossible<String, SerdeError>;
    type SerializeTupleStruct = Impossible<String, SerdeError>;
    type SerializeTupleVariant = Impossible<String, SerdeError>;
    type SerializeMap = Impossible<String, SerdeError>;
    type SerializeStruct = Impossible<String, SerdeError>;
    type SerializeStructVariant = Impossible<String, SerdeError>;

    fn is_human_readable(&self) -> bool {
        true
    }

    fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_owned())
    }

    fn serialize_bool(self, _: bool) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_i8(self, _: i8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_i16(self, _: i16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_i32(self, _: i32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_i64(self, _: i64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_u8(self, _: u8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_u16(self, _: u16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_u32(self, _: u32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_u64(self, _: u64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_f32(self, _: f32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_f64(self, _: f64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_char(self, _: char) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_some<T: ?Sized + serde::Serialize>(self, _: &T) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_newtype_struct<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_newtype_variant<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(SerdeError::new("expected str"))
    }
}

impl Serializer for CompactSerializer {
    type Ok = Vec<u8>;
    type Error = SerdeError;
    type SerializeSeq = Impossible<Vec<u8>, SerdeError>;
    type SerializeTuple = Impossible<Vec<u8>, SerdeError>;
    type SerializeTupleStruct = Impossible<Vec<u8>, SerdeError>;
    type SerializeTupleVariant = Impossible<Vec<u8>, SerdeError>;
    type SerializeMap = Impossible<Vec<u8>, SerdeError>;
    type SerializeStruct = Impossible<Vec<u8>, SerdeError>;
    type SerializeStructVariant = Impossible<Vec<u8>, SerdeError>;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<Self::Ok, Self::Error> {
        Ok(v.to_vec())
    }

    fn serialize_bool(self, _: bool) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_i8(self, _: i8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_i16(self, _: i16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_i32(self, _: i32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_i64(self, _: i64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_u8(self, _: u8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_u16(self, _: u16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_u32(self, _: u32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_u64(self, _: u64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_f32(self, _: f32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_f64(self, _: f64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_char(self, _: char) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_str(self, _: &str) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_some<T: ?Sized + serde::Serialize>(self, _: &T) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_newtype_struct<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_newtype_variant<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(SerdeError::new("expected bytes"))
    }
}

impl<'de> Deserializer<'de> for ReadableStrDeserializer<'de> {
    type Error = SerdeError;

    fn is_human_readable(&self) -> bool {
        true
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_str(self.text)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

impl<'de> Deserializer<'de> for CompactDeserializer<'de> {
    type Error = SerdeError;

    fn is_human_readable(&self) -> bool {
        false
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.mode {
            CompactMode::Bytes => visitor.visit_bytes(self.bytes),
            CompactMode::ByteBuf => visitor.visit_byte_buf(self.bytes.to_vec()),
            CompactMode::Seq => visitor.visit_seq(ByteSeq { bytes: self.bytes }),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

impl<'de> SeqAccess<'de> for ByteSeq<'de> {
    type Error = SerdeError;

    fn next_element_seed<T>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error>
    where
        T: de::DeserializeSeed<'de>,
    {
        let Some((&first, rest)): Option<(&u8, &[u8])> = self.bytes.split_first() else {
            return Ok(None);
        };
        self.bytes = rest;
        seed.deserialize(U8Deserializer { byte: first }).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.bytes.len())
    }
}

impl<'de> Deserializer<'de> for U8Deserializer {
    type Error = SerdeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_u8(self.byte)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

/// Checks that the data round-trips through [enc::serde] in human-readable and compact formats.
pub(crate) fn check_serde_encode(
    coder: &dyn Coder,
    data: &[u8],
    expected_encoded: &str,
    round_trip: &[u8],
) {
    let serialized: String =
        enc::serde::serialize(coder, data, ReadableSerializer).expect("the data serializes");
    assert_eq!(serialized, expected_encoded, "coder={coder:?}");
    let text: ReadableStrDeserializer = ReadableStrDeserializer {
        text: expected_encoded,
    };
    let decoded: Vec<u8> = enc::serde::deserialize(coder, text).expect("the data is valid");
    assert_eq!(decoded, round_trip, "coder={coder:?}");
    check_serde_compact(coder, data);
    check_serde_array(coder, expected_encoded, round_trip);
}

/// Checks that the data round-trips through [enc::serde] in a compact format.
fn check_serde_compact(coder: &dyn Coder, data: &[u8]) {
    let compact: Vec<u8> =
        enc::serde::serialize(coder, data, CompactSerializer).expect("the data serializes");
    assert_eq!(compact, data, "coder={coder:?}");
    for mode in [CompactMode::Bytes, CompactMode::ByteBuf, CompactMode::Seq] {
        let bytes: CompactDeserializer = CompactDeserializer { bytes: data, mode };
        let decoded: Vec<u8> = enc::serde::deserialize(coder, bytes).expect("the data is valid");
        assert_eq!(decoded, data, "coder={coder:?} mode={mode:?}");
    }
}

/// Checks that encoded data deserializes as an array only when it decodes to the array's length.
fn check_serde_array(coder: &dyn Coder, encoded: &str, round_trip: &[u8]) {
    let text: ReadableStrDeserializer = ReadableStrDeserializer { text: encoded };
    let array: Result<[u8; 4], SerdeError> = enc::serde::deserialize(coder, text);
    assert_eq!(array.is_ok(), round_trip.len() == 4, "coder={coder:?}");
    if let Ok(array) = array {
        assert_eq!(array.as_slice(), round_trip, "coder={coder:?}");
    }
}

/// Checks the human-readable deserialization of [enc::serde] for arbitrary data.
///
/// # Note
/// - The result is checked against `valid` and `decoded`.
/// - Data that isn't UTF-8 is skipped.
pub(crate) fn check_serde_decode(coder: &dyn Coder, data: &[u8], valid: bool, decoded: &[u8]) {
    let Ok(text): Result<&str, _> = core::str::from_utf8(data) else {
        return;
    };
    let result: Result<Vec<u8>, SerdeError> =
        enc::serde::deserialize(coder, ReadableStrDeserializer { text });
    if valid {
        assert_eq!(result.as_deref(), Ok(decoded), "coder={coder:?}");
    } else {
        assert!(result.is_err(), "coder={coder:?}");
    }
}
