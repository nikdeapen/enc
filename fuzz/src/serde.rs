use crate::Coder;
use core::fmt::{self, Display, Formatter};
use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::ser::{self, Serializer};
use serde::{forward_to_deserialize_any, ser::Impossible};

/// Checks `enc::serde` human-readable and compact round-trips for the `coder` and `data`.
pub fn check_serde_encode(
    coder: &dyn Coder,
    data: &[u8],
    expected_encoded: &str,
    round_trip: &[u8],
) {
    let serialized: String = enc::serde::serialize(coder, data, ReadableSerializer).unwrap();
    assert_eq!(serialized, expected_encoded, "coder={coder:?}");
    let decoded: Vec<u8> =
        enc::serde::deserialize(coder, ReadableStrDeserializer(expected_encoded)).unwrap();
    assert_eq!(decoded, round_trip, "coder={coder:?}");

    let compact: Vec<u8> = enc::serde::serialize(coder, data, CompactSerializer).unwrap();
    assert_eq!(compact, data, "coder={coder:?}");
    for mode in [CompactMode::Bytes, CompactMode::ByteBuf, CompactMode::Seq] {
        let decoded: Vec<u8> =
            enc::serde::deserialize(coder, CompactDeserializer { bytes: data, mode }).unwrap();
        assert_eq!(decoded, data, "coder={coder:?} mode={mode:?}");
    }
    let array: Result<[u8; 4], SerdeError> =
        enc::serde::deserialize(coder, ReadableStrDeserializer(expected_encoded));
    assert_eq!(array.is_ok(), round_trip.len() == 4, "coder={coder:?}");
    if let Ok(array) = array {
        assert_eq!(array.as_slice(), round_trip, "coder={coder:?}");
    }
}

/// Checks the human-readable deserialization of `enc::serde` for arbitrary `data`.
///
/// The result is checked against `valid` and `decoded`.
pub fn check_serde_decode(coder: &dyn Coder, data: &[u8], valid: bool, decoded: &[u8]) {
    let Ok(text): Result<&str, _> = core::str::from_utf8(data) else {
        return;
    };
    let result: Result<Vec<u8>, SerdeError> =
        enc::serde::deserialize(coder, ReadableStrDeserializer(text));
    if valid {
        assert_eq!(result.as_deref(), Ok(decoded), "coder={coder:?}");
    } else {
        assert!(result.is_err(), "coder={coder:?}");
    }
}

/// A minimal serde error used by the in-memory fuzz serializers and deserializers.
#[derive(Clone, Eq, PartialEq, Debug)]
struct SerdeError(String);

impl Display for SerdeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SerdeError {}

impl ser::Error for SerdeError {
    fn custom<T: Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

impl de::Error for SerdeError {
    fn custom<T: Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

/// A human-readable serializer that only accepts strings.
struct ReadableSerializer;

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
        Err(SerdeError("expected str".into()))
    }
    fn serialize_i8(self, _: i8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_i16(self, _: i16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_i32(self, _: i32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_i64(self, _: i64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_u8(self, _: u8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_u16(self, _: u16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_u32(self, _: u32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_u64(self, _: u64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_f32(self, _: f32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_f64(self, _: f64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_char(self, _: char) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_some<T: ?Sized + serde::Serialize>(self, _: &T) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_newtype_struct<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_newtype_variant<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(SerdeError("expected str".into()))
    }
}

/// A non-human-readable serializer that only accepts raw bytes.
struct CompactSerializer;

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
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_i8(self, _: i8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_i16(self, _: i16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_i32(self, _: i32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_i64(self, _: i64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_u8(self, _: u8) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_u16(self, _: u16) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_u32(self, _: u32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_u64(self, _: u64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_f32(self, _: f32) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_f64(self, _: f64) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_char(self, _: char) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_str(self, _: &str) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_some<T: ?Sized + serde::Serialize>(self, _: &T) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_newtype_struct<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_newtype_variant<T: ?Sized + serde::Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(SerdeError("expected bytes".into()))
    }
}

/// A human-readable deserializer that feeds a single string to the visitor.
struct ReadableStrDeserializer<'de>(&'de str);

impl<'de> Deserializer<'de> for ReadableStrDeserializer<'de> {
    type Error = SerdeError;

    fn is_human_readable(&self) -> bool {
        true
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_str(self.0)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

/// How `CompactDeserializer` presents raw bytes to `BytesVisitor`.
#[derive(Copy, Clone, Debug)]
enum CompactMode {
    /// With `visit_bytes`.
    Bytes,

    /// With `visit_byte_buf`.
    ByteBuf,

    /// With `visit_seq`, one `u8` at a time.
    Seq,
}

/// A non-human-readable deserializer that feeds raw bytes in different serde forms.
struct CompactDeserializer<'de> {
    bytes: &'de [u8],
    mode: CompactMode,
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
            CompactMode::Seq => visitor.visit_seq(ByteSeq(self.bytes)),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

/// A sequence access over a byte slice.
struct ByteSeq<'de>(&'de [u8]);

impl<'de> SeqAccess<'de> for ByteSeq<'de> {
    type Error = SerdeError;

    fn next_element_seed<T>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error>
    where
        T: de::DeserializeSeed<'de>,
    {
        let Some((&first, rest)): Option<(&u8, &[u8])> = self.0.split_first() else {
            return Ok(None);
        };
        self.0 = rest;
        seed.deserialize(U8Deserializer(first)).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.0.len())
    }
}

/// A deserializer for a single `u8` element inside `ByteSeq`.
struct U8Deserializer(u8);

impl<'de> Deserializer<'de> for U8Deserializer {
    type Error = SerdeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_u8(self.0)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}
