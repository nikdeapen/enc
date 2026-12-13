use crate::Error;
use crate::util::{read_optional_byte, read_single_byte};
use std::io::Read;

/// A value that can decode itself from a `Read` prefix.
///
/// # Note
/// - The impl does not need to fully drain the `Read`.
/// - The impl must read the entire encoded value.
/// - The impl must not read past the end of the encoded value.
/// - An encoded value must be at least one byte in length.
///
/// # Examples
/// ```
/// use enc::DecodeFromReadPrefix;
/// use enc::var_int::VarInt32;
///
/// let mut r: &[u8] = b"\xAC\x02\x01";
/// let first: VarInt32 = VarInt32::decode_from_read_prefix(&mut r)?;
/// let second: VarInt32 = VarInt32::decode_from_read_prefix(&mut r)?;
/// assert_eq!((first.value(), second.value()), (300, 1));
/// assert!(VarInt32::decode_from_read_prefix_optional(&mut r)?.is_none());
/// # Ok::<(), enc::Error>(())
/// ```
pub trait DecodeFromReadPrefix: Sized {
    /// Decodes a value from the `Read` prefix.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the value is invalid.
    /// - `Stream` if the `Read` fails, or ends before the value does.
    fn decode_from_read_prefix<R>(r: &mut R) -> Result<Self, Error>
    where
        R: Read + ?Sized,
    {
        let first: u8 = read_single_byte(r)?;
        Self::decode_from_read_prefix_with_first_byte(r, first)
    }

    /// Decodes a value from the `Read` prefix given the `first` byte.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the value is invalid.
    /// - `Stream` if the `Read` fails, or ends before the value does.
    fn decode_from_read_prefix_with_first_byte<R>(r: &mut R, first: u8) -> Result<Self, Error>
    where
        R: Read + ?Sized;

    /// Decodes an optional value from the `Read` prefix.
    ///
    /// Returns `None` if the `Read` is empty.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the value is invalid.
    /// - `Stream` if the `Read` fails, or ends before the value does.
    fn decode_from_read_prefix_optional<R>(r: &mut R) -> Result<Option<Self>, Error>
    where
        R: Read + ?Sized,
    {
        if let Some(first) = read_optional_byte(r)? {
            Ok(Some(Self::decode_from_read_prefix_with_first_byte(
                r, first,
            )?))
        } else {
            Ok(None)
        }
    }
}
