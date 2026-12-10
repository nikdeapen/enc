use crate::util::{read_optional_byte, read_single_byte};
use crate::var_int::VarIntSize;
use crate::{DecodeFromRead, DecodeFromReadPrefix, Error};
use std::io::{Read, Take};

/// A value that can decode itself from a `Read` prefix, after its length as a var-int.
///
/// # Note
/// - Every `DecodeFromRead` value is one, so a stream can hold values that don't end themselves.
/// - The length frames the value, so the value is invalid unless it fills the length exactly.
pub trait DecodeFromReadLengthPrefixed: DecodeFromRead {
    /// Decodes a value from the `Read` prefix, after its length as a var-int.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length is invalid, or the value is invalid or doesn't fill the length.
    /// - `Stream` if the `Read` fails or is empty.
    fn decode_from_read_length_prefixed<R>(r: &mut R) -> Result<Self, Error>
    where
        R: Read,
    {
        let first: u8 = read_single_byte(r)?;
        Self::decode_from_read_length_prefixed_with_first_byte(r, first)
    }

    /// Decodes a value from the `Read` prefix, after its length as a var-int, given the `first` byte of the length.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length is invalid, or the value is invalid or doesn't fill the length.
    /// - `Stream` if the `Read` fails.
    fn decode_from_read_length_prefixed_with_first_byte<R>(
        r: &mut R,
        first: u8,
    ) -> Result<Self, Error>
    where
        R: Read,
    {
        let len: usize = VarIntSize::decode_from_read_prefix_with_first_byte(r, first)?.value();
        const _: () = assert!(usize::BITS <= u64::BITS);
        let mut frame: Take<&mut R> = r.take(len as u64);
        let value: Self = Self::decode_from_read(&mut frame)?;
        if frame.limit() == 0 {
            Ok(value)
        } else {
            Err(Error::invalid_encoded_data())
        }
    }

    /// Decodes an optional value from the `Read` prefix, after its length as a var-int.
    ///
    /// Returns `None` if the `Read` is empty, like at the end of a stream of values.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the length is invalid, or the value is invalid or doesn't fill the length.
    /// - `Stream` if the `Read` fails.
    fn decode_from_read_length_prefixed_optional<R>(r: &mut R) -> Result<Option<Self>, Error>
    where
        R: Read,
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

#[cfg(test)]
mod tests {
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
            R: Read,
        {
            let mut text: String = String::default();
            r.read_to_string(&mut text)
                .map_err(Error::invalid_encoded_data_with)?;
            Ok(Self { text })
        }
    }

    #[test]
    fn decode_from_read_length_prefixed() {
        let test_cases: &[(&[u8], Option<&str>, &[u8])] = &[
            (b"\x00", Some(""), b""),
            (b"\x03abc", Some("abc"), b""),
            (b"\x03abcxyz", Some("abc"), b"xyz"),
            (b"\x03ab", None, b""), // the value is shorter than the length
            (b"\x02\xC3\x28", None, b""), // the value is invalid
            (b"\x80", None, b""),   // the length is cut off
            (b"", None, b""),       // the `Read` is empty
        ];

        for (input, expected, remaining) in test_cases {
            let mut r: &[u8] = input;
            let result: Option<Text> = Text::decode_from_read_length_prefixed(&mut r).ok();
            let text: Option<&str> = result.as_ref().map(|result: &Text| result.text.as_str());
            assert_eq!(text, *expected, "input={input:?}");
            if expected.is_some() {
                assert_eq!(r, *remaining, "input={input:?}");
            }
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
        assert!(matches!(result, Err(Error::InvalidEncodedData { .. })));
    }
}
