use crate::IncrementalDecoder;
use crate::util::TruncateOnDrop;
use alloc::vec::Vec;
use std::io;
use std::io::Read;

/// Responsible for decoding the encoded data of an inner [Read] as it is read, a part at a time.
///
/// # Validation
/// Like the other decoders, the data is not validated.
///
/// Invalid data decodes to unspecified bytes without a panic.
///
/// # Errors
/// A read fails with `InvalidData` if the decoder fails.
///
/// The index of the error is from the start of the encoded data.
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
    offset: usize,
    decoded: Vec<u8>,
    position: usize,
    ended: bool,
}

impl<D, R> DecodeReader<D, R> {
    //! Constants

    /// The most chars read from the inner read at a time.
    const CHUNK_LEN: usize = 8 * 1024;
}

impl<D, R> DecodeReader<D, R>
where
    D: IncrementalDecoder,
    R: Read,
{
    //! Construction

    /// Creates a decode reader that decodes the `inner` read with the `decoder`.
    #[must_use]
    pub fn new(decoder: D, inner: R) -> Self {
        Self {
            decoder,
            inner,
            chars: Vec::default(),
            chars_len: 0,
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
    /// All of the chars are decoded once the inner read ends.
    ///
    /// # Errors
    /// - Any error of the inner read.
    /// - `InvalidData` if the decoder fails.
    fn fill(&mut self) -> io::Result<()> {
        let ended: bool = self.read_chars()? == 0;
        let decodable_len: usize = if ended {
            self.chars_len
        } else {
            self.decoder.decodable_len(&self.chars[..self.chars_len])
        };
        if decodable_len == 0 && !ended {
            return Ok(());
        }
        self.decode_chars(decodable_len)?;
        self.ended = ended;
        Ok(())
    }

    /// Reads more chars from the inner read.
    ///
    /// Returns the number of chars read, which is `0` once the inner read ends.
    ///
    /// # Errors
    /// - Any error of the inner read.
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
            .map_err(|error| error.with_offset(self.offset))?;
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
}
