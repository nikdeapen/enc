use crate::util::TruncateOnDrop;
use crate::{Error, IncrementalDecoder};
use alloc::vec::Vec;
use std::io;
use std::io::Read;

/// Responsible for decoding the encoded data of an inner [Read] as it is read.
///
/// # Validation
/// - Decoding does not validate the data.
/// - Invalid data decodes to unspecified bytes without a panic.
///
/// # Errors
/// - A read fails with `InvalidData` if the decoder fails.
/// - The index of the error is from the start of the encoded data.
/// - An error about a number of chars has the index of the first of them.
///
/// # Memory
/// - The chars of a block are kept in memory until the block is whole.
/// - These include any chars that the decoder skips. (ex: whitespace in Ascii85)
/// - Limit the length of untrusted data. (ex: with [Read::take])
///
/// # Examples
/// ```
/// use enc::DecodeReader;
/// use enc::base_64::Base64;
/// use std::io::Read;
///
/// let encoded: &[u8] = b"SGVsbG8sIFdvcmxkIQ==";
/// let mut reader: DecodeReader<Base64, &[u8]> = DecodeReader::new(Base64::STANDARD, encoded);
///
/// let mut decoded: String = String::default();
/// reader.read_to_string(&mut decoded)?;
/// assert_eq!(decoded, "Hello, World!");
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug)]
pub struct DecodeReader<D, R> {
    decoder: D,
    inner: R,
    chars: Vec<u8>,
    chars_len: usize,

    /// The number of chars to have before the next search for whole blocks.
    search_len: usize,

    offset: usize,
    decoded: Vec<u8>,
    position: usize,
    ended: bool,
}

impl<D, R> DecodeReader<D, R> {
    //! Constants

    /// The most chars read from the inner read at a time.
    const CHUNK_LEN: usize = 8 * 1024;

    /// The most chars without a whole block that are searched again after every read.
    const MAX_SEARCH_LEN: usize = 1024;
}

impl<D, R> DecodeReader<D, R>
where
    D: IncrementalDecoder,
    R: Read,
{
    //! Construction

    /// Creates the [DecodeReader].
    #[must_use]
    pub fn new(decoder: D, inner: R) -> Self {
        Self {
            decoder,
            inner,
            chars: Vec::default(),
            chars_len: 0,
            search_len: 0,
            offset: 0,
            decoded: Vec::default(),
            position: 0,
            ended: false,
        }
    }
}

impl<D, R> DecodeReader<D, R> {
    //! Properties

    /// Gets the decoder.
    #[must_use]
    pub const fn decoder(&self) -> &D {
        &self.decoder
    }

    /// Gets the inner read.
    #[must_use]
    pub const fn inner(&self) -> &R {
        &self.inner
    }

    /// Converts the decode reader into its inner read.
    ///
    /// # Note
    /// - The chars it read but didn't decode yet are lost.
    #[must_use]
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<D, R> DecodeReader<D, R>
where
    D: IncrementalDecoder,
    R: Read,
{
    //! Decoding

    /// Reads more chars from the inner read and decodes the whole blocks of them.
    ///
    /// # Errors
    /// - Any error of the inner read.
    /// - `InvalidData` if the decoder fails.
    ///
    /// # Note
    /// - All of the chars are decoded once the inner read ends.
    fn fill(&mut self) -> io::Result<()> {
        let ended: bool = self.read_chars()? == 0;
        let decodable_len: usize = if ended {
            self.chars_len
        } else {
            self.search_chars()
        };
        if decodable_len == 0 && !ended {
            return Ok(());
        }
        self.decode_chars(decodable_len)?;
        self.ended = ended;
        Ok(())
    }

    /// Gets the length of the whole blocks at the start of the chars.
    ///
    /// # Note
    /// - A decoder can skip any number of chars inside a block. So a block can be very long.
    /// - Each search starts over at the first char. Searching after every read would be quadratic.
    /// - So many chars without a whole block are only searched again once they double.
    fn search_chars(&mut self) -> usize {
        if self.chars_len < self.search_len {
            return 0;
        }
        let decodable_len: usize = self.decoder.decodable_len(&self.chars[..self.chars_len]);
        self.search_len = if decodable_len == 0 && self.chars_len > Self::MAX_SEARCH_LEN {
            self.chars_len * 2
        } else {
            0
        };
        decodable_len
    }

    /// Reads more chars from the inner read and gets how many it read.
    ///
    /// # Errors
    /// - Any error of the inner read.
    ///
    /// # Note
    /// - It's `0` once the inner read ends.
    fn read_chars(&mut self) -> io::Result<usize> {
        if self.chars.is_empty() {
            self.chars.resize(Self::CHUNK_LEN, 0);
        } else if self.chars_len == self.chars.len() {
            self.chars.resize(self.chars.len() + Self::CHUNK_LEN, 0);
        }
        let available: usize = self.chars.len() - self.chars_len;
        let read: usize = self.inner.read(&mut self.chars[self.chars_len..])?;
        debug_assert!(read <= available);
        let read: usize = read.min(available);
        self.chars_len += read;
        Ok(read)
    }

    /// Decodes the first `len` chars as the decoded data to read.
    ///
    /// # Errors
    /// - `InvalidData` if the decoder fails.
    fn decode_chars(&mut self, len: usize) -> io::Result<()> {
        self.decoded.clear();
        self.position = 0;
        let mut guard: TruncateOnDrop = TruncateOnDrop {
            target: &mut self.decoded,
            len: 0,
        };
        self.decoder
            .decode_to_vec(&self.chars[..len], guard.target)
            .map_err(|error: Error| match error {
                // The error is about all of these chars. (ex: how many there are)
                Error::InvalidEncodedData(error) if error.index().is_none() => {
                    error.with_index(self.offset).into()
                }
                error => error.with_offset(self.offset),
            })?;
        guard.len = guard.target.len();
        self.chars.copy_within(len..self.chars_len, 0);
        self.chars_len -= len;
        self.offset = self.offset.saturating_add(len);
        Ok(())
    }
}

impl<D, R> Read for DecodeReader<D, R>
where
    D: IncrementalDecoder,
    R: Read,
{
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.position == self.decoded.len() && !self.ended && !buf.is_empty() {
            self.fill()?;
        }
        let rest: &[u8] = &self.decoded[self.position..];
        let len: usize = rest.len().min(buf.len());
        buf[..len].copy_from_slice(&rest[..len]);
        self.position += len;
        Ok(len)
    }
}

#[cfg(all(test, feature = "hex"))]
mod tests {
    use crate::hex::Hex;
    use crate::{DecodeReader, Decoder, Error, IncrementalDecoder};
    use std::io::{self, ErrorKind, Read};

    /// A decoder that appends bytes to the target before it fails.
    struct DirtyDecoder;

    impl Decoder for DirtyDecoder {
        fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
            Ok(data.len())
        }

        fn decode_to_slice(&self, _data: &[u8], _target: &mut [u8]) -> Result<usize, Error> {
            Err(Error::invalid_encoded_data())
        }

        fn decode_to_vec(&self, _data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
            target.extend_from_slice(b"corrupt");
            Err(Error::invalid_encoded_data())
        }
    }

    impl IncrementalDecoder for DirtyDecoder {
        fn decodable_len(&self, data: &[u8]) -> usize {
            data.len()
        }
    }

    #[test]
    fn retry_after_final_decode_error() {
        let mut reader: DecodeReader<Hex, &[u8]> = DecodeReader::new(Hex::LOWER, b"486");
        let mut buf: [u8; 8] = [0; 8];
        // The first read decodes the first complete byte.
        assert_eq!(reader.read(&mut buf).unwrap(), 1);
        assert_eq!(&buf[..1], b"H");
        // The trailing odd char fails on EOF and keeps failing if retried.
        let first: io::Error = reader.read(&mut buf).unwrap_err();
        assert_eq!(first.kind(), ErrorKind::InvalidData);
        let second: io::Error = reader.read(&mut buf).unwrap_err();
        assert_eq!(second.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn dirty_target_on_error_does_not_leak() {
        let mut reader: DecodeReader<DirtyDecoder, &[u8]> = DecodeReader::new(DirtyDecoder, b"abc");
        let mut buf: [u8; 8] = [0; 8];
        assert_eq!(
            reader.read(&mut buf).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        // Retrying must not return the partial bytes pushed before the error.
        assert_eq!(
            reader.read(&mut buf).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }

    #[test]
    fn names_the_index_of_the_chars_that_are_left() {
        let mut reader: DecodeReader<Hex, &[u8]> = DecodeReader::new(Hex::LOWER, b"48656c6c6f2");
        let mut decoded: Vec<u8> = Vec::default();
        let error: io::Error = reader
            .read_to_end(&mut decoded)
            .expect_err("the last byte has 1 char");
        assert_eq!(decoded, b"Hello");
        let message: &str =
            "invalid encoded data at index 10: invalid number of chars: 1 (must be even)";
        assert_eq!(error.to_string(), message);
    }

    #[test]
    #[cfg(feature = "base-32")]
    fn decodes_a_block_with_many_skipped_chars() {
        use crate::base_32::Base32;

        // The first read has too many chars without a whole block to search them again soon.
        // They fill the buffer. So it has to grow for the rest of the block.
        let start: String = format!("ZG{}", "-".repeat(8 * 1024));
        let encoded: io::Chain<&[u8], &[u8]> = start.as_bytes().chain(b"ZZZZZGZG".as_slice());
        let mut reader: DecodeReader<Base32, io::Chain<&[u8], &[u8]>> =
            DecodeReader::new(Base32::CROCKFORD, encoded);
        let mut decoded: Vec<u8> = Vec::default();
        reader.read_to_end(&mut decoded).expect("the data is valid");
        assert_eq!(decoded, [252, 63, 255, 255, 240, 252]);
    }

    /// A decoder that skips every char and counts the chars it searches for whole blocks.
    #[derive(Default)]
    struct SkippingDecoder {
        searched: core::cell::Cell<usize>,
    }

    impl Decoder for SkippingDecoder {
        fn decoded_len(&self, _data: &[u8]) -> Result<usize, Error> {
            Ok(0)
        }

        fn decode_to_slice(&self, _data: &[u8], _target: &mut [u8]) -> Result<usize, Error> {
            Ok(0)
        }
    }

    impl IncrementalDecoder for SkippingDecoder {
        fn decodable_len(&self, data: &[u8]) -> usize {
            self.searched.set(self.searched.get() + data.len());
            0
        }
    }

    #[test]
    fn searches_a_long_block_in_linear_time() {
        let data: Vec<u8> = vec![b'-'; 32 * 1024];
        let decoder: SkippingDecoder = SkippingDecoder::default();
        let mut reader: DecodeReader<&SkippingDecoder, &[u8]> = DecodeReader::new(&decoder, &data);
        let mut decoded: Vec<u8> = Vec::default();
        reader
            .read_to_end(&mut decoded)
            .expect("the decoder accepts any data");
        assert_eq!(decoded, b"");
        let searched: usize = decoder.searched.get();
        assert!(searched <= 2 * data.len(), "searched={searched}");
    }
}
