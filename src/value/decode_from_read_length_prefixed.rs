use crate::util::{read_optional_byte, read_single_byte};
use crate::var_int::VarIntSize;
use crate::{DecodeFromRead, DecodeFromReadPrefix, EncodedLen, Error};
use std::io;
use std::io::ErrorKind::UnexpectedEof;
use std::io::{Read, Take};

/// A value that can decode itself from a `Read` prefix, after its length as a var-int.
///
/// # Note
/// - Every `DecodeFromRead` value is one, so a stream can hold values that don't end themselves.
/// - The length frames the value, so the value is invalid unless it fills the length exactly.
/// - Nothing past the length is read, so the next value of a stream is left in the `Read`.
///
/// # Examples
/// ```
/// use enc::DecodeFromReadLengthPrefixed;
/// use enc::var_int::VarInt32;
///
/// let mut r: &[u8] = b"\x02\xAC\x02\x01\x01";
/// let mut values: Vec<u32> = Vec::default();
/// while let Some(value) = VarInt32::decode_from_read_length_prefixed_optional(&mut r)? {
///     values.push(value.value());
/// }
/// assert_eq!(values, [300, 1]);
/// # Ok::<(), enc::Error>(())
/// ```
pub trait DecodeFromReadLengthPrefixed: DecodeFromRead {
    /// Decodes a value from the `Read` prefix, after its length as a var-int.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length or the value is invalid, or the value doesn't fill the length exactly.
    /// - `Stream` if the `Read` fails, or ends before the length does.
    fn decode_from_read_length_prefixed<R>(r: &mut R) -> Result<Self, Error>
    where
        R: Read + ?Sized,
    {
        let first: u8 = read_single_byte(r)?;
        Self::decode_from_read_length_prefixed_with_first_byte(r, first)
    }

    /// Decodes a value from the `Read` prefix, after its length as a var-int, given the `first` byte of the length.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length or the value is invalid, or the value doesn't fill the length exactly.
    /// - `Stream` if the `Read` fails, or ends before the length does.
    fn decode_from_read_length_prefixed_with_first_byte<R>(
        r: &mut R,
        first: u8,
    ) -> Result<Self, Error>
    where
        R: Read + ?Sized,
    {
        let len: usize = VarIntSize::decode_from_read_prefix_with_first_byte(r, first)?.value();
        const _: () = assert!(usize::BITS <= u64::BITS);
        let mut frame: Take<&mut R> = (&mut *r).take(len as u64);
        match Self::decode_from_read(&mut frame) {
            Ok(value) if frame.limit() == 0 => Ok(value),
            Ok(_) => Err(unfilled_frame_error(&mut frame, len)),
            Err(error) => Err(frame_error(frame.limit(), len, error)),
        }
    }

    /// Decodes an optional value from the `Read` prefix, after its length as a var-int.
    ///
    /// Returns `None` if the `Read` is empty, like at the end of a stream of values.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length or the value is invalid, or the value doesn't fill the length exactly.
    /// - `Stream` if the `Read` fails, or ends before the length does.
    fn decode_from_read_length_prefixed_optional<R>(r: &mut R) -> Result<Option<Self>, Error>
    where
        R: Read + ?Sized,
    {
        match read_optional_byte(r)? {
            Some(first) => {
                Self::decode_from_read_length_prefixed_with_first_byte(r, first).map(Some)
            }
            None => Ok(None),
        }
    }
}

impl<T> DecodeFromReadLengthPrefixed for T where T: DecodeFromRead {}

/// Gets the length of the var-int prefix of a value with the `len`.
pub(crate) fn prefix_len(len: usize) -> usize {
    // The length of a var-int can't fail.
    VarIntSize::from(len).encoded_len().unwrap_or_default()
}

/// Creates the error for a value that ended before its `frame` of the `len` did.
///
/// # Note
/// - A byte left in the `frame` means the value is shorter than its length, which is invalid data.
/// - No byte left means the `Read` ended before the length did.
/// - The byte is read from the `frame`, so nothing past the length is read.
fn unfilled_frame_error<R>(frame: &mut Take<R>, len: usize) -> Error
where
    R: Read,
{
    let limit: u64 = frame.limit();
    match read_optional_byte(frame) {
        Ok(Some(_)) => shorter_error(len, limit),
        Ok(None) => Error::Stream(io::Error::from(UnexpectedEof)),
        Err(error) => Error::Stream(error),
    }
}

/// Creates the error for a value that ended with `limit` bytes of its frame of the `len` left.
pub(crate) fn shorter_error(len: usize, limit: u64) -> Error {
    // The `limit` is at most the `len`, so subtracting first cannot underflow.
    let index: usize = prefix_len(len).saturating_add(len - limit as usize);
    Error::invalid_encoded_data_at(index, "the value is shorter than its length")
}

/// Converts the `error` of decoding a value in its frame of the `len`, which has `limit` bytes left.
///
/// # Note
/// - The end of a frame with no bytes left means the length is too short for the value, which is invalid data.
/// - The index of an error of the value is moved past the prefix, so it counts from the start of the prefix.
pub(crate) fn frame_error(limit: u64, len: usize, error: Error) -> Error {
    let prefix_len: usize = prefix_len(len);
    match error {
        Error::Stream(error) if error.kind() == UnexpectedEof && limit == 0 => {
            let index: usize = prefix_len.saturating_add(len);
            Error::invalid_encoded_data_at(index, "the value is longer than its length")
        }
        error => error.with_offset(prefix_len),
    }
}

#[cfg(test)]
mod tests {
    use crate::var_int::VarInt32;
    use crate::{DecodeFromRead, DecodeFromReadLengthPrefixed, Error};
    use std::io::Read;

    /// A string that reads to the end of its `Read`, so it doesn't end itself.
    #[derive(Clone, Eq, PartialEq, Debug)]
    struct Text {
        text: String,
    }

    impl DecodeFromRead for Text {
        fn decode_from_read<R>(r: &mut R) -> Result<Self, Error>
        where
            R: Read + ?Sized,
        {
            let mut text: String = String::default();
            r.read_to_string(&mut text)
                .map_err(Error::invalid_encoded_data_with)?;
            Ok(Self { text })
        }
    }

    /// The input, the decoded value or the kind of error, & the bytes left in the `Read`.
    type TestCase<'a, T> = (&'a [u8], Result<T, &'a str>, &'a [u8]);

    /// Gets the kind of the `error`, for the tests.
    fn kind(error: &Error) -> &'static str {
        match error {
            Error::InvalidEncodedData { .. } => "invalid",
            Error::Stream(_) => "stream",
            _ => "other",
        }
    }

    #[test]
    fn decode_from_read_length_prefixed() {
        let test_cases: &[TestCase<&str>] = &[
            (b"\x00", Ok(""), b""),
            (b"\x03abc", Ok("abc"), b""),
            (b"\x03abcxyz", Ok("abc"), b"xyz"),
            (b"\x03ab", Err("stream"), b""), // the `Read` ends before the length
            (b"\x02\xC3\x28", Err("invalid"), b""), // the value is invalid
            (b"\x80\x00", Err("invalid"), b""), // the length is invalid
            (b"\x80", Err("stream"), b""),   // the `Read` ends in the length
            (b"", Err("stream"), b""),       // the `Read` is empty
        ];

        for (input, expected, remaining) in test_cases {
            let mut r: &[u8] = input;
            let result: Result<Text, Error> = Text::decode_from_read_length_prefixed(&mut r);
            let result: Result<&str, &str> = match &result {
                Ok(text) => Ok(text.text.as_str()),
                Err(error) => Err(kind(error)),
            };
            assert_eq!(result, *expected, "input={input:?}");
            if expected.is_ok() {
                assert_eq!(r, *remaining, "input={input:?}");
            }
        }
    }

    #[test]
    fn decode_from_read_length_prefixed_ended() {
        let test_cases: &[TestCase<u32>] = &[
            (b"\x02\xAC\x02", Ok(300), b""),
            (b"\x01\x01\x02", Ok(1), b"\x02"),
            (b"\x01\x80\x01", Err("invalid"), b""), // the length is too short for the value
            (b"\x02\x01\x02", Err("invalid"), b""), // the value is shorter than the length
            (b"\x02\x80", Err("stream"), b""),      // the `Read` ends before the length
            (b"\x05\x01", Err("stream"), b""),      // the `Read` ends before the length
        ];

        for (input, expected, remaining) in test_cases {
            let mut r: &[u8] = input;
            let result: Result<VarInt32, Error> =
                VarInt32::decode_from_read_length_prefixed(&mut r);
            let result: Result<u32, &str> = match &result {
                Ok(value) => Ok(value.value()),
                Err(error) => Err(kind(error)),
            };
            assert_eq!(result, *expected, "input={input:?}");
            if expected.is_ok() {
                assert_eq!(r, *remaining, "input={input:?}");
            }
        }
    }

    #[test]
    fn invalid_reasons() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"\x80\x00", "at index 1: the var-int ends with a zero byte"),
            (
                b"\x02\x80\x00",
                "at index 2: the var-int ends with a zero byte",
            ),
            (
                b"\x01\x80\x01",
                "at index 2: the value is longer than its length",
            ),
            (
                b"\x02\x01\x02",
                "at index 2: the value is shorter than its length",
            ),
        ];
        for (input, reason) in test_cases {
            let mut r: &[u8] = input;
            let result: Result<VarInt32, Error> =
                VarInt32::decode_from_read_length_prefixed(&mut r);
            let expected: String = format!("invalid encoded data {reason}");
            assert_eq!(
                result.map_err(|e| e.to_string()),
                Err(expected),
                "input={input:?}"
            );
        }
    }

    #[test]
    fn decode_from_read_length_prefixed_optional() {
        let mut r: &[u8] = b"\x01a\x00\x02bc";
        let mut texts: Vec<String> = Vec::default();
        while let Some(text) = Text::decode_from_read_length_prefixed_optional(&mut r).unwrap() {
            texts.push(text.text);
        }
        assert_eq!(texts, ["a", "", "bc"]);

        let mut r: &[u8] = b"\x02a";
        let result: Result<Option<Text>, Error> =
            Text::decode_from_read_length_prefixed_optional(&mut r);
        assert!(matches!(result, Err(Error::Stream(_))));
    }

    #[test]
    fn shorter_error_max_len() {
        use crate::EncodeToSlice;
        use crate::var_int::VarIntSize;

        // A `usize::MAX` length prefix followed by a 1-byte var-int and an extra byte must not overflow.
        let mut input: Vec<u8> = VarIntSize::from(usize::MAX).encode_as_vec().unwrap();
        let prefix_len: usize = input.len();
        input.extend_from_slice(b"\x00\x00");
        let mut r: &[u8] = &input;
        let error: Error = VarInt32::decode_from_read_length_prefixed(&mut r).unwrap_err();
        assert_eq!(error.index(), Some(prefix_len + 1));
    }
}
