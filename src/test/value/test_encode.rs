use crate::test::hex;
use crate::{EncodeToSlice, EncodeToWrite, EncodedLen, Error};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Debug;
use std::io::Cursor;

/// Tests the encoding traits.
pub fn test_encode<T>(value: &T, expected: &[u8])
where
    T: EncodedLen + EncodeToSlice + EncodeToWrite + Debug,
{
    test_encoded_len(value, expected.len());
    test_encode_to_slice(value, expected);
    test_append_to_vec(value, expected);
    test_encode_to_write(value, expected);
}

/// Tests the `EncodedLen` trait.
pub fn test_encoded_len<T>(value: &T, expected: usize)
where
    T: EncodedLen + Debug,
{
    match value.encoded_len() {
        Ok(encoded_len) => {
            assert_eq!(encoded_len, expected, "value={value:?}");
        }
        Err(error) => {
            panic!("value={value:?} error={error:?}");
        }
    }
}

/// Tests the `EncodeToSlice` trait.
///
/// # Note
/// - The targets hold guard bytes, so a byte that the encoding skips or writes past its length shows up.
pub fn test_encode_to_slice<T>(value: &T, expected: &[u8])
where
    T: EncodeToSlice + Debug,
{
    for target_len in [expected.len(), expected.len() + GUARD_LEN] {
        let mut target: Vec<u8> = vec![GUARD; target_len];
        match value.encode_to_slice(&mut target) {
            Ok(encoded_len) => {
                assert_eq!(encoded_len, expected.len(), "value={value:?}");
                check_encoded(value, &target, expected);
            }
            Err(error) => panic!("value={value:?} error={error:?}"),
        }
    }

    test_encode_to_slice_unchecked(value, expected);
    test_encode_to_short_slice(value, expected);
}

/// The byte that fills a target, so a byte that the encoding skips or writes past its length shows up.
const GUARD: u8 = 0xA5;

/// The number of guard bytes after the encoded length of a target.
const GUARD_LEN: usize = 8;

/// Checks the `target` holds the `expected` encoding of the `value`, & only guard bytes after it.
fn check_encoded<T>(value: &T, target: &[u8], expected: &[u8])
where
    T: Debug,
{
    let (encoded, after): (&[u8], &[u8]) = target.split_at(expected.len());
    assert_eq!(
        encoded,
        expected,
        "value={value:?} encoded={} expected={}",
        hex(encoded),
        hex(expected)
    );
    let is_guarded: bool = after.iter().all(|b| *b == GUARD);
    assert!(is_guarded, "value={value:?} after={}", hex(after));
}

/// Tests the `encode_to_slice_unchecked` function returns the length it writes, even when `debug_assert` is off.
fn test_encode_to_slice_unchecked<T>(value: &T, expected: &[u8])
where
    T: EncodeToSlice + Debug,
{
    test_encoded_len(value, expected.len());
    let mut target: Vec<u8> = vec![GUARD; expected.len() + GUARD_LEN];
    // SAFETY: The `target` is longer than the `encoded_len`, which is checked above.
    let encoded_len: usize = unsafe { value.encode_to_slice_unchecked(&mut target) };
    assert_eq!(encoded_len, expected.len(), "value={value:?}");
    check_encoded(value, &target, expected);
}

/// Tests the `encode_to_slice` function fails for a target that is too short, without a write to it.
fn test_encode_to_short_slice<T>(value: &T, expected: &[u8])
where
    T: EncodeToSlice + Debug,
{
    if let Some(target_len) = expected.len().checked_sub(1) {
        let mut target: Vec<u8> = vec![GUARD; target_len];
        match value.encode_to_slice(&mut target) {
            Ok(encoded_len) => panic!("value={value:?} encoded_len={encoded_len}"),
            Err(Error::InsufficientTargetSpace) => check_encoded(value, &target, &[]),
            Err(error) => panic!("value={value:?} error={error:?}"),
        }
    }
}

/// Tests the `append_to_vec` & `encode_as_vec` functions of the `EncodeToSlice` trait.
///
/// # Note
/// - The value is appended to a vec whose spare capacity holds guard bytes, so a byte that the encoding skips
///   shows up as a guard byte.
pub fn test_append_to_vec<T>(value: &T, expected: &[u8])
where
    T: EncodeToSlice + Debug,
{
    const PREFIX_LEN: usize = 2;

    let mut buffer: Vec<u8> = Vec::default();
    match value.append_to_vec(&mut buffer) {
        Ok(encoded_len) => {
            assert_eq!(encoded_len, expected.len(), "value={value:?}");
            assert_eq!(
                buffer.as_slice(),
                expected,
                "value={value:?} encoded={} expected={}",
                hex(buffer.as_slice()),
                hex(expected)
            );
        }
        Err(error) => {
            panic!("value={value:?} error={error:?}");
        }
    }

    let mut buffer: Vec<u8> = vec![GUARD; PREFIX_LEN + expected.len() + 1];
    buffer.truncate(PREFIX_LEN);
    match value.append_to_vec(&mut buffer) {
        Ok(encoded_len) => {
            assert_eq!(encoded_len, expected.len(), "value={value:?}");
            assert_eq!(
                &buffer[..PREFIX_LEN],
                &[GUARD; PREFIX_LEN],
                "value={value:?}"
            );

            let encoded: &[u8] = &buffer[PREFIX_LEN..];
            assert_eq!(
                encoded,
                expected,
                "value={value:?} encoded={} expected={}",
                hex(encoded),
                hex(expected)
            );
        }
        Err(error) => {
            panic!("value={value:?} error={error:?}");
        }
    }

    match value.encode_as_vec() {
        Ok(encoded) => {
            assert_eq!(
                encoded.as_slice(),
                expected,
                "value={value:?} encoded={} expected={}",
                hex(encoded.as_slice()),
                hex(expected)
            );
        }
        Err(error) => {
            panic!("value={value:?} error={error:?}");
        }
    }
}

/// Tests the `EncodeToWrite` trait.
pub fn test_encode_to_write<T>(value: &T, expected: &[u8])
where
    T: EncodeToWrite + Debug,
{
    let mut w: Cursor<Vec<u8>> = Cursor::new(Vec::new());
    match value.encode_to_write(&mut w) {
        Ok(encoded_len) => {
            assert_eq!(encoded_len, expected.len(), "value={value:?}");

            let buffer: Vec<u8> = w.into_inner();
            assert_eq!(buffer.len(), expected.len(), "value={value:?}");

            let encoded: &[u8] = &buffer[..expected.len()];
            assert_eq!(
                encoded,
                expected,
                "value={value:?} encoded={} expected={}",
                hex(encoded),
                hex(expected)
            );
        }
        Err(error) => {
            panic!("value={value:?} error={error:?}");
        }
    }
}
