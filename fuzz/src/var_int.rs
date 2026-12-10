use core::fmt::Debug;
use enc::var_int::{VarInt16, VarInt32, VarInt64, VarInt128, VarIntSize};
use enc::{
    DecodeFromReadLengthPrefixed, DecodeFromReadPrefix, DecodeFromSlice, EncodeToSlice,
    EncodeToWriteLengthPrefixed, Error,
};

/// The traits of a var-int type that the checks use.
trait VarIntCodec:
    DecodeFromSlice
    + DecodeFromReadPrefix
    + DecodeFromReadLengthPrefixed
    + EncodeToSlice
    + EncodeToWriteLengthPrefixed
    + Debug
{
}

impl<T> VarIntCodec for T where
    T: DecodeFromSlice
        + DecodeFromReadPrefix
        + DecodeFromReadLengthPrefixed
        + EncodeToSlice
        + EncodeToWriteLengthPrefixed
        + Debug
{
}

/// Checks every var-int type with the `data`: its decoding against the reference, & the round trip of a value from it.
pub fn check_var_ints(data: &[u8]) {
    let value: u128 = value_of(data);
    check_var_int(
        data,
        value,
        u16::BITS,
        |v: VarInt16| v.value() as u128,
        |v| VarInt16::from(v as u16),
    );
    check_var_int(
        data,
        value,
        u32::BITS,
        |v: VarInt32| v.value() as u128,
        |v| VarInt32::from(v as u32),
    );
    check_var_int(
        data,
        value,
        u64::BITS,
        |v: VarInt64| v.value() as u128,
        |v| VarInt64::from(v as u64),
    );
    check_var_int(
        data,
        value,
        u128::BITS,
        |v: VarInt128| v.value(),
        VarInt128::from,
    );
    check_var_int(
        data,
        value,
        usize::BITS,
        |v: VarIntSize| v.value() as u128,
        |v| VarIntSize::from(v as usize),
    );
}

/// Gets a value from the `data`: its first 16 bytes, shifted right by its 17th byte, so values of every length show up.
fn value_of(data: &[u8]) -> u128 {
    let mut bytes: [u8; 16] = [0; 16];
    let len: usize = data.len().min(16);
    bytes[..len].copy_from_slice(&data[..len]);
    let shift: u32 = data.get(16).copied().unwrap_or(0) as u32 % u128::BITS;
    u128::from_le_bytes(bytes) >> shift
}

/// Checks the var-int type `T` of `bits` with the `data` & the `value`.
///
/// # Note
/// - The `value` is cut to the `bits`, & `to` & `from` convert the type to & from a `u128`.
fn check_var_int<T>(data: &[u8], value: u128, bits: u32, to: fn(T) -> u128, from: fn(u128) -> T)
where
    T: VarIntCodec,
{
    check_decode(data, bits, to);
    let value: u128 = value & (u128::MAX >> (u128::BITS - bits));
    check_round_trip(value, to, from);
}

/// Checks the decoding of the var-int type `T` of `bits` from the `data` matches the reference.
fn check_decode<T>(data: &[u8], bits: u32, to: fn(T) -> u128)
where
    T: DecodeFromSlice + DecodeFromReadPrefix + Debug,
{
    let expected: Option<(u128, usize)> = reference_decode(data, bits);
    let whole: Option<u128> = expected
        .filter(|(_, len)| *len == data.len())
        .map(|(value, _)| value);
    match T::decode_from_slice(data) {
        Ok(decoded) => assert_eq!(Some(to(decoded)), whole, "bits={bits}"),
        Err(Error::InvalidEncodedData { .. }) => assert_eq!(None, whole, "bits={bits}"),
        Err(error) => panic!("bits={bits} error={error:?}"),
    }

    let mut r: &[u8] = data;
    let decoded: Option<(u128, usize)> = T::decode_from_read_prefix(&mut r)
        .ok()
        .map(|decoded: T| (to(decoded), data.len() - r.len()));
    assert_eq!(decoded, expected, "bits={bits}");
}

/// Checks the `value` of the var-int type `T` encodes as the reference does & decodes back, with & without a length prefix.
fn check_round_trip<T>(value: u128, to: fn(T) -> u128, from: fn(u128) -> T)
where
    T: VarIntCodec,
{
    let encoded: Vec<u8> = from(value).encode_as_vec().unwrap();
    assert_eq!(encoded, reference_encode(value), "value={value}");
    let decoded: u128 = to(T::decode_from_slice(&encoded).unwrap());
    assert_eq!(decoded, value, "value={value}");

    let mut framed: Vec<u8> = Vec::default();
    let framed_len: usize = from(value)
        .encode_to_write_length_prefixed(&mut framed)
        .unwrap();
    assert_eq!(framed_len, framed.len(), "value={value}");
    let decoded: u128 = to(T::decode_from_read_length_prefixed(&mut framed.as_slice()).unwrap());
    assert_eq!(decoded, value, "value={value}");
}

/// Decodes the var-int of `bits` at the start of the `data`, as the spec says, bit by bit.
///
/// Returns the value & its encoded length, or `None` if it is cut off, too big, or ends with a zero byte after its first.
pub fn reference_decode(data: &[u8], bits: u32) -> Option<(u128, usize)> {
    let mut value: u128 = 0;
    for (index, b) in data.iter().enumerate() {
        let shift: u32 = 7 * index as u32;
        let part: u128 = (b & 0x7F) as u128;
        if shift >= bits || (shift + 7 > bits && part >> (bits - shift) != 0) {
            return None;
        }
        value |= part << shift;
        if b & 0x80 == 0 {
            return (index == 0 || *b != 0).then_some((value, index + 1));
        }
    }
    None
}

/// Encodes the `value` as a var-int, as the spec says, 7 bits at a time from the lowest.
pub fn reference_encode(mut value: u128) -> Vec<u8> {
    let mut encoded: Vec<u8> = Vec::default();
    loop {
        let part: u8 = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            encoded.push(part);
            return encoded;
        }
        encoded.push(part | 0x80);
    }
}
