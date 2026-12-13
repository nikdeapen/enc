use crate::var_int::VarIntSize;
use crate::{EncodeToWrite, EncodedLen, Error};
use std::io::Write;

/// A value that can encode itself to a `Write`, after its length as a var-int.
///
/// # Note
/// - Every value with an `EncodedLen` & an `EncodeToWrite` is one, so a stream can hold values that don't end themselves.
/// - The length is the `encoded_len`, so the `encode_to_write` of the value writes exactly that many bytes.
///
/// # Examples
/// ```
/// use enc::EncodeToWriteLengthPrefixed;
/// use enc::var_int::VarInt32;
///
/// let mut target: Vec<u8> = Vec::default();
/// let len: usize = VarInt32::from(300u32).encode_to_write_length_prefixed(&mut target)?;
/// assert_eq!(target, b"\x02\xAC\x02");
/// assert_eq!(len, 3);
/// # Ok::<(), enc::Error>(())
/// ```
pub trait EncodeToWriteLengthPrefixed: EncodedLen + EncodeToWrite {
    /// Encodes the value to the `Write`, after its length as a var-int.
    ///
    /// Returns the length of the prefix & the encoded value.
    ///
    /// # Errors
    /// - Any error of `encoded_len`, like `InvalidValue`, before a write.
    /// - `Stream` if the `Write` fails.
    fn encode_to_write_length_prefixed<W>(&self, w: &mut W) -> Result<usize, Error>
    where
        W: Write + ?Sized,
    {
        let encoded_len: usize = self.encoded_len()?;
        let prefix_len: usize = VarIntSize::from(encoded_len).encode_to_write(w)?;
        let also_encoded_len: usize = self.encode_to_write(w)?;
        debug_assert_eq!(encoded_len, also_encoded_len);
        Ok(prefix_len.saturating_add(encoded_len))
    }
}

impl<T> EncodeToWriteLengthPrefixed for T where T: EncodedLen + EncodeToWrite + ?Sized {}

#[cfg(test)]
mod tests {
    use crate::EncodeToWriteLengthPrefixed;
    use crate::var_int::VarInt32;

    #[test]
    fn encode_to_write_length_prefixed() {
        let test_cases: &[(u32, &[u8])] = &[
            (0, b"\x01\x00"),
            (0x7F, b"\x01\x7F"),
            (300, b"\x02\xAC\x02"),
            (u32::MAX, b"\x05\xFF\xFF\xFF\xFF\x0F"),
        ];

        for (value, expected) in test_cases {
            let mut target: Vec<u8> = Vec::default();
            let len: usize = VarInt32::from(*value)
                .encode_to_write_length_prefixed(&mut target)
                .unwrap();
            assert_eq!(target, *expected, "value={value}");
            assert_eq!(len, expected.len(), "value={value}");
        }
    }
}
