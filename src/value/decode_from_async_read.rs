use crate::Error;
use tokio::io::AsyncRead;

/// A value that can decode itself from an `AsyncRead`.
pub trait DecodeFromAsyncRead: Sized {
    /// Decodes a value from the `AsyncRead`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the value is invalid.
    /// - `Stream` if the `AsyncRead` fails, or ends before the value does.
    fn decode_from_async_read<R>(r: &mut R) -> impl Future<Output = Result<Self, Error>> + Send
    where
        R: AsyncRead + Unpin + Send + ?Sized;
}
