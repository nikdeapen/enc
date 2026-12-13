use crate::value::decode_from_read_length_prefixed::{frame_error, shorter_error};
use crate::var_int::VarIntSize;
use crate::{DecodeFromAsyncRead, Error};
use std::io;
use std::io::ErrorKind::{Interrupted, UnexpectedEof};
use tokio::io::{AsyncRead, AsyncReadExt, Take};

/// A value that can decode itself from an `AsyncRead` prefix, after its length as a var-int.
///
/// # Note
/// - Every `DecodeFromAsyncRead` value is one, so a stream can hold values that don't end themselves.
/// - The length frames the value, so the value is invalid unless it fills the length exactly.
/// - Nothing past the length is read, so the next value of a stream is left in the `AsyncRead`.
///
/// # Examples
/// ```
/// use enc::var_int::VarInt32;
/// use enc::{DecodeFromAsyncReadLengthPrefixed, Error};
/// use tokio::io::AsyncRead;
///
/// async fn read_values<R>(r: &mut R) -> Result<Vec<u32>, Error>
/// where
///     R: AsyncRead + Unpin + Send,
/// {
///     let mut values: Vec<u32> = Vec::default();
///     while let Some(value) = VarInt32::decode_from_async_read_length_prefixed_optional(r).await? {
///         values.push(value.value());
///     }
///     Ok(values)
/// }
/// ```
pub trait DecodeFromAsyncReadLengthPrefixed: DecodeFromAsyncRead {
    /// Decodes a value from the `AsyncRead` prefix, after its length as a var-int.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length or the value is invalid, or the value doesn't fill the length exactly.
    /// - `Stream` if the `AsyncRead` fails, or ends before the length does.
    fn decode_from_async_read_length_prefixed<R>(
        r: &mut R,
    ) -> impl Future<Output = Result<Self, Error>> + Send
    where
        R: AsyncRead + Unpin + Send + ?Sized,
    {
        async move {
            let first: u8 = r.read_u8().await?;
            Self::decode_from_async_read_length_prefixed_with_first_byte(r, first).await
        }
    }

    /// Decodes a value from the `AsyncRead` prefix, after its length as a var-int, given the `first` byte of the length.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length or the value is invalid, or the value doesn't fill the length exactly.
    /// - `Stream` if the `AsyncRead` fails, or ends before the length does.
    fn decode_from_async_read_length_prefixed_with_first_byte<R>(
        r: &mut R,
        first: u8,
    ) -> impl Future<Output = Result<Self, Error>> + Send
    where
        R: AsyncRead + Unpin + Send + ?Sized,
    {
        async move {
            let len: usize = VarIntSize::decode_from_async_read_with_first_byte(r, first)
                .await?
                .value();
            const _: () = assert!(usize::BITS <= u64::BITS);
            let mut frame: Take<&mut R> = (&mut *r).take(len as u64);
            match Self::decode_from_async_read(&mut frame).await {
                Ok(value) if frame.limit() == 0 => return Ok(value),
                // The value is dropped before the next read, so the future is `Send` without the value being `Send`.
                Ok(_) => {}
                Err(error) => return Err(frame_error(frame.limit(), len, error)),
            }
            Err(unfilled_frame_error(&mut frame, len).await)
        }
    }

    /// Decodes an optional value from the `AsyncRead` prefix, after its length as a var-int.
    ///
    /// Returns `None` if the `AsyncRead` is empty, like at the end of a stream of values.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length or the value is invalid, or the value doesn't fill the length exactly.
    /// - `Stream` if the `AsyncRead` fails, or ends before the length does.
    fn decode_from_async_read_length_prefixed_optional<R>(
        r: &mut R,
    ) -> impl Future<Output = Result<Option<Self>, Error>> + Send
    where
        R: AsyncRead + Unpin + Send + ?Sized,
    {
        async move {
            match read_optional_byte(r).await? {
                Some(first) => {
                    Self::decode_from_async_read_length_prefixed_with_first_byte(r, first)
                        .await
                        .map(Some)
                }
                None => Ok(None),
            }
        }
    }
}

impl<T> DecodeFromAsyncReadLengthPrefixed for T where T: DecodeFromAsyncRead {}

/// Reads an optional byte from the `AsyncRead`, retrying on `Interrupted`.
async fn read_optional_byte<R>(r: &mut R) -> io::Result<Option<u8>>
where
    R: AsyncRead + Unpin + ?Sized,
{
    let mut byte: [u8; 1] = [0];
    loop {
        match r.read(&mut byte).await {
            Ok(0) => return Ok(None),
            Ok(_) => return Ok(Some(byte[0])),
            Err(error) if error.kind() == Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Creates the error for a value that ended before its `frame` of the `len` did.
///
/// # Note
/// - A byte left in the `frame` means the value is shorter than its length, which is invalid data.
/// - No byte left means the `AsyncRead` ended before the length did.
/// - The byte is read from the `frame`, so nothing past the length is read.
async fn unfilled_frame_error<R>(frame: &mut Take<R>, len: usize) -> Error
where
    R: AsyncRead + Unpin,
{
    let limit: u64 = frame.limit();
    match read_optional_byte(frame).await {
        Ok(Some(_)) => shorter_error(len, limit),
        Ok(None) => Error::Stream(io::Error::from(UnexpectedEof)),
        Err(error) => Error::Stream(error),
    }
}

#[cfg(test)]
mod tests {
    use crate::util::block_on;
    use crate::var_int::VarInt32;
    use crate::{DecodeFromAsyncReadLengthPrefixed, Error};

    /// The input, the decoded value or the error, & the bytes left in the `AsyncRead`.
    type TestCase<'a> = (&'a [u8], Result<u32, &'a str>, &'a [u8]);

    #[test]
    fn decode_from_async_read_length_prefixed() {
        let test_cases: &[TestCase] = &[
            (b"\x02\xAC\x02", Ok(300), b""),
            (b"\x01\x01\x02", Ok(1), b"\x02"),
            (
                b"\x80\x00",
                Err("at index 1: the var-int ends with a zero byte"),
                b"",
            ),
            (
                b"\x01\x80\x01",
                Err("at index 2: the value is longer than its length"),
                b"",
            ),
            (
                b"\x02\x01\x02",
                Err("at index 2: the value is shorter than its length"),
                b"",
            ),
            (b"\x02\x80", Err("stream"), b""),
            (b"\x05\x01", Err("stream"), b""),
            (b"", Err("stream"), b""),
        ];
        for (input, expected, remaining) in test_cases {
            let mut r: &[u8] = input;
            let result: Result<VarInt32, Error> =
                block_on(VarInt32::decode_from_async_read_length_prefixed(&mut r));
            let result: Result<u32, String> = match result {
                Ok(value) => Ok(value.value()),
                Err(Error::Stream(_)) => Err("stream".to_string()),
                Err(error) => Err(error.to_string().replace("invalid encoded data ", "")),
            };
            assert_eq!(result, expected.map_err(str::to_string), "input={input:?}");
            if expected.is_ok() {
                assert_eq!(r, *remaining, "input={input:?}");
            }
        }
    }

    #[test]
    fn decode_from_async_read_length_prefixed_optional() {
        let mut r: &[u8] = b"\x01\x01\x02\xAC\x02";
        let mut values: Vec<u32> = Vec::default();
        while let Some(value) = block_on(VarInt32::decode_from_async_read_length_prefixed_optional(
            &mut r,
        ))
        .unwrap()
        {
            values.push(value.value());
        }
        assert_eq!(values, [1, 300]);
    }

    #[test]
    fn decode_from_async_read_length_prefixed_interrupted() {
        use core::pin::Pin;
        use core::task::{Context, Poll};
        use std::io::{self, ErrorKind};
        use tokio::io::{AsyncRead, ReadBuf};

        struct InterruptedReader<'a> {
            data: &'a [u8],
            interrupt_next: bool,
        }

        impl AsyncRead for InterruptedReader<'_> {
            fn poll_read(
                mut self: Pin<&mut Self>,
                _cx: &mut Context<'_>,
                buf: &mut ReadBuf<'_>,
            ) -> Poll<io::Result<()>> {
                self.interrupt_next = !self.interrupt_next;
                if self.interrupt_next {
                    return Poll::Ready(Err(io::Error::from(ErrorKind::Interrupted)));
                }
                if let Some((&first, rest)) = self.data.split_first() {
                    buf.put_slice(&[first]);
                    self.data = rest;
                }
                Poll::Ready(Ok(()))
            }
        }

        let mut r: InterruptedReader = InterruptedReader {
            data: b"\x02\xAC\x02",
            interrupt_next: false,
        };
        let value: VarInt32 = block_on(VarInt32::decode_from_async_read_length_prefixed_optional(
            &mut r,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(value.value(), 300);
        assert!(
            block_on(VarInt32::decode_from_async_read_length_prefixed_optional(
                &mut r
            ))
            .unwrap()
            .is_none()
        );
    }
}
