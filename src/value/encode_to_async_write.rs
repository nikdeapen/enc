use crate::Error;
use tokio::io::AsyncWrite;

/// A value that can encode itself to an `AsyncWrite`.
pub trait EncodeToAsyncWrite {
    /// Encodes the value to the `AsyncWrite`.
    ///
    /// Returns the length of the encoded value.
    ///
    /// # Errors
    /// - `Stream` if the `AsyncWrite` fails.
    fn encode_to_async_write<W>(
        &self,
        w: &mut W,
    ) -> impl Future<Output = Result<usize, Error>> + Send
    where
        W: AsyncWrite + Unpin + Send + ?Sized;
}
