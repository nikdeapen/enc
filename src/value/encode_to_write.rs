use crate::Error;
use std::io::Write;

/// A value that can encode itself to a `Write`.
///
/// # Examples
/// ```
/// use enc::EncodeToWrite;
/// use enc::var_int::VarInt32;
///
/// let mut target: Vec<u8> = Vec::default();
/// VarInt32::from(300u32).encode_to_write(&mut target)?;
/// VarInt32::from(1u32).encode_to_write(&mut target)?;
/// assert_eq!(target, b"\xAC\x02\x01");
/// # Ok::<(), enc::Error>(())
/// ```
pub trait EncodeToWrite {
    /// Encodes the value to the `Write`.
    ///
    /// Returns the length of the encoded value.
    ///
    /// # Errors
    /// - `InvalidValue` if the value can't be encoded.
    /// - `Stream` if the `Write` fails.
    fn encode_to_write<W>(&self, w: &mut W) -> Result<usize, Error>
    where
        W: Write + ?Sized;
}

impl<T: EncodeToWrite + ?Sized> EncodeToWrite for &T {
    fn encode_to_write<W>(&self, w: &mut W) -> Result<usize, Error>
    where
        W: Write + ?Sized,
    {
        (**self).encode_to_write(w)
    }
}
