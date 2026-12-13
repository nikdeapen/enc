use crate::Error;
use tokio::io::AsyncWrite;

/// A value that can encode itself to an `AsyncWrite`.
///
/// # Examples
/// ```
/// use enc::var_int::VarInt32;
/// use enc::{EncodeToAsyncWrite, Error};
/// use tokio::io::AsyncWrite;
///
/// async fn write_values<W>(values: &[u32], w: &mut W) -> Result<(), Error>
/// where
///     W: AsyncWrite + Unpin + Send,
/// {
///     for value in values {
///         VarInt32::from(*value).encode_to_async_write(w).await?;
///     }
///     Ok(())
/// }
/// ```
pub trait EncodeToAsyncWrite {
    /// Encodes the value to the `AsyncWrite`.
    ///
    /// Returns the length of the encoded value.
    ///
    /// # Errors
    /// - `InvalidValue` if the value can't be encoded.
    /// - `Stream` if the `AsyncWrite` fails.
    fn encode_to_async_write<W>(
        &self,
        w: &mut W,
    ) -> impl Future<Output = Result<usize, Error>> + Send
    where
        W: AsyncWrite + Unpin + Send + ?Sized;
}

impl<T: EncodeToAsyncWrite + Sync + ?Sized> EncodeToAsyncWrite for &T {
    fn encode_to_async_write<W>(
        &self,
        w: &mut W,
    ) -> impl Future<Output = Result<usize, Error>> + Send
    where
        W: AsyncWrite + Unpin + Send + ?Sized,
    {
        (**self).encode_to_async_write(w)
    }
}
