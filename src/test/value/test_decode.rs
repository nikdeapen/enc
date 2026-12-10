use crate::test::hex;
use crate::util::read_optional_byte;
use crate::var_int::VarIntSize;
use crate::{
    DecodeFromRead, DecodeFromReadPrefix, DecodeFromSlice, DecodeFromSliceBorrowed, EncodeToWrite,
    Error,
};
use alloc::vec::Vec;
use core::fmt::Debug;
use std::io::Cursor;

/// Tests the decoding traits.
pub fn test_decode<T>(encoded: &[u8], expected: &T, add_len_prefix: bool)
where
    T: DecodeFromRead + DecodeFromReadPrefix + PartialEq + Debug,
{
    test_decode_from_read(encoded, expected);
    test_decode_from_read_prefix(encoded, expected, add_len_prefix);
}

/// Tests the `DecodeFromRead` trait.
pub fn test_decode_from_read<T>(encoded: &[u8], expected: &T)
where
    T: DecodeFromRead + PartialEq + Debug,
{
    let mut r: Cursor<Vec<u8>> = Cursor::new(encoded.into());

    match T::decode_from_read(&mut r) {
        Ok(decoded) => {
            assert_eq!(&decoded, expected, "encoded={}", hex(encoded));
            assert_eq!(
                read_optional_byte(&mut r).unwrap(),
                None,
                "encoded={}",
                hex(encoded)
            );
        }
        Err(error) => {
            panic!(
                "encoded={} expected={:?}, error={:?}",
                hex(encoded),
                expected,
                error
            )
        }
    }
}

/// Tests the `DecodeFromReadPrefix` trait, with a length prefix before the `encoded` value if `add_len_prefix`.
///
/// # Note
/// - The value ends itself, so it reads none of the byte after it, & no strict prefix of the input decodes.
pub fn test_decode_from_read_prefix<T>(encoded: &[u8], expected: &T, add_len_prefix: bool)
where
    T: DecodeFromReadPrefix + PartialEq + Debug,
{
    let mut input: Vec<u8> = Vec::default();
    if add_len_prefix {
        VarIntSize::from(encoded.len())
            .encode_to_write(&mut input)
            .unwrap();
    }
    input.extend_from_slice(encoded);
    input.push(0);

    let mut r: &[u8] = input.as_slice();
    match T::decode_from_read_prefix(&mut r) {
        Ok(decoded) => {
            assert_eq!(&decoded, expected, "encoded={}", hex(encoded));
            assert_eq!(r, [0], "encoded={}", hex(encoded));
        }
        Err(error) => panic!(
            "encoded={} expected={expected:?}, error={error:?}",
            hex(encoded)
        ),
    }

    test_decode_from_cut_read_prefix::<T>(&input[..input.len() - 1]);
}

/// Tests that no strict prefix of the `input` decodes from a `Read` prefix.
fn test_decode_from_cut_read_prefix<T>(input: &[u8])
where
    T: DecodeFromReadPrefix + Debug,
{
    for len in 0..input.len() {
        let mut r: &[u8] = &input[..len];
        let result: Result<T, Error> = T::decode_from_read_prefix(&mut r);
        assert!(result.is_err(), "input={} len={len}", hex(input));
    }
}

/// Tests the `DecodeFromSlice` trait.
pub fn test_decode_from_slice<T>(encoded: &[u8], expected: &T)
where
    T: DecodeFromSlice + PartialEq + Debug,
{
    match T::decode_from_slice(encoded) {
        Ok(decoded) => {
            assert_eq!(&decoded, expected, "encoded={}", hex(encoded));
        }
        Err(error) => {
            panic!(
                "encoded={} expected={:?}, error={:?}",
                hex(encoded),
                expected,
                error
            )
        }
    }
}

/// Tests the [DecodeFromSliceBorrowed] trait.
pub fn test_decode_from_slice_borrowed<'a, T>(encoded: &'a [u8], expected: &T)
where
    T: DecodeFromSliceBorrowed<'a> + PartialEq + Debug,
{
    match T::decode_from_slice_borrowed(encoded) {
        Ok(decoded) => {
            assert_eq!(&decoded, expected, "encoded={}", hex(encoded));
        }
        Err(error) => {
            panic!(
                "encoded={} expected={:?}, error={:?}",
                hex(encoded),
                expected,
                error
            )
        }
    }
}

/// Tests the `DecodeFromSlice` trait rejects each strict prefix of the `encoded` value, & the value with a byte after it.
///
/// # Note
/// - This only holds for a value that ends itself, like a var-int.
pub fn test_decode_from_slice_ended<T>(encoded: &[u8])
where
    T: DecodeFromSlice + Debug,
{
    let mut inputs: Vec<Vec<u8>> = (0..encoded.len())
        .map(|len| encoded[..len].to_vec())
        .collect();
    inputs.push([encoded, &[0]].concat());

    for input in inputs {
        match T::decode_from_slice(&input) {
            Ok(decoded) => panic!("input={} decoded={decoded:?}", hex(&input)),
            Err(Error::InvalidEncodedData { .. }) => {}
            Err(error) => panic!("input={} error={error:?}", hex(&input)),
        }
    }
}
