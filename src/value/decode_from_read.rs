use crate::Error;
use std::io::Read;

/// A value that can decode itself from a `Read`.
///
/// # Examples
/// ```
/// use enc::DecodeFromRead;
/// use enc::var_int::VarInt32;
///
/// let value: VarInt32 = VarInt32::decode_from_read(&mut b"\xAC\x02".as_slice())?;
/// assert_eq!(value.value(), 300);
/// # Ok::<(), enc::Error>(())
/// ```
pub trait DecodeFromRead: Sized {
    /// Decodes a value from the `Read`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the value is invalid.
    /// - `Stream` if the `Read` fails, or ends before the value does.
    ///
    /// # Note
    /// - The `Read` holds only the value, so a value that doesn't end itself reads to the end of the `Read`.
    /// - A value that ends itself, like a var-int, stops at its end & doesn't check for more, since that needs another read.
    fn decode_from_read<R>(r: &mut R) -> Result<Self, Error>
    where
        R: Read + ?Sized;
}
