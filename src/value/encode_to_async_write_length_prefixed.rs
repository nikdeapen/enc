use crate::var_int::VarIntSize;
use crate::{EncodeToAsyncWrite, EncodedLen, Error};
use tokio::io::AsyncWrite;

/// A value that can encode itself to an `AsyncWrite`, after its length as a var-int.
///
/// # Note
/// - Every value with an `EncodedLen` & an `EncodeToAsyncWrite` is one, so a stream can hold values that don't end themselves.
/// - The length is the `encoded_len`, so the `encode_to_async_write` of the value writes exactly that many bytes.
///
/// # Examples
/// ```
/// use enc::var_int::VarInt32;
/// use enc::{EncodeToAsyncWriteLengthPrefixed, Error};
/// use tokio::io::AsyncWrite;
///
/// async fn write_value<W>(value: u32, w: &mut W) -> Result<usize, Error>
/// where
///     W: AsyncWrite + Unpin + Send,
/// {
///     VarInt32::from(value).encode_to_async_write_length_prefixed(w).await
/// }
/// ```
pub trait EncodeToAsyncWriteLengthPrefixed: EncodedLen + EncodeToAsyncWrite + Sync {
    /// Encodes the value to the `AsyncWrite`, after its length as a var-int.
    ///
    /// Returns the length of the prefix & the encoded value.
    ///
    /// # Errors
    /// - Any error of `encoded_len`, like `InvalidValue`, before a write.
    /// - `Stream` if the `AsyncWrite` fails.
    fn encode_to_async_write_length_prefixed<W>(
        &self,
        w: &mut W,
    ) -> impl Future<Output = Result<usize, Error>> + Send
    where
        W: AsyncWrite + Unpin + Send + ?Sized,
    {
        async move {
            let encoded_len: usize = self.encoded_len()?;
            let prefix: VarIntSize = VarIntSize::from(encoded_len);
            let prefix_len: usize = prefix.encode_to_async_write(w).await?;
            let also_encoded_len: usize = self.encode_to_async_write(w).await?;
            debug_assert_eq!(encoded_len, also_encoded_len);
            Ok(prefix_len.saturating_add(encoded_len))
        }
    }
}

impl<T> EncodeToAsyncWriteLengthPrefixed for T where
    T: EncodedLen + EncodeToAsyncWrite + Sync + ?Sized
{
}

#[cfg(test)]
mod tests {
    use crate::EncodeToAsyncWriteLengthPrefixed;
    use crate::util::block_on;
    use crate::var_int::VarInt32;

    #[test]
    fn encode_to_async_write_length_prefixed() {
        let test_cases: &[(u32, &[u8])] = &[
            (0, b"\x01\x00"),
            (300, b"\x02\xAC\x02"),
            (u32::MAX, b"\x05\xFF\xFF\xFF\xFF\x0F"),
        ];
        for (value, expected) in test_cases {
            let mut target: Vec<u8> = Vec::default();
            let value: VarInt32 = VarInt32::from(*value);
            let len: usize =
                block_on(value.encode_to_async_write_length_prefixed(&mut target)).unwrap();
            assert_eq!(target, *expected, "value={value}");
            assert_eq!(len, expected.len(), "value={value}");
        }
    }
}
