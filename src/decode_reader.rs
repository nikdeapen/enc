use crate::IncrementalDecoder;
use crate::util::TruncateOnDrop;
use alloc::vec::Vec;
use std::io;
use std::io::Read;

/// The most chars read from the inner read at a time.
const CHUNK_LEN: usize = 8 * 1024;

/// Responsible for reading encoded data from an inner `Read` & decoding it as it is read, a part at a time.
///
/// # Validation
/// Like the other decoders, the data is not validated, so invalid data decodes to unspecified bytes without a panic.
///
/// # Errors
/// A read fails with `InvalidData` if the decoder fails, with the index of the error from the start of the encoded data.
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
    offset: usize,
    decoded: Vec<u8>,
    position: usize,
    ended: bool,
}

impl<D, R> DecodeReader<D, R>
where
    D: IncrementalDecoder,
    R: Read,
{
    //! Construction

    /// Creates a decode reader that reads the encoded data from the `inner` read & decodes it with the `decoder`.
    #[must_use]
    pub fn new(decoder: D, inner: R) -> Self {
        Self {
            decoder,
            inner,
            chars: Vec::default(),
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

    /// Reads more chars from the inner read & decodes the whole blocks of them, or all of them once the inner read ends.
    ///
    /// # Errors
    /// - Any error of the inner read.
    /// - `InvalidData` if the decoder fails.
    fn fill(&mut self) -> io::Result<()> {
        let ended: bool = self.read_chars()? == 0;
        let decodable_len: usize = if ended {
            self.chars.len()
        } else {
            self.decoder.decodable_len(&self.chars)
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
        let len: usize = self.chars.len();
        self.chars.resize(len + CHUNK_LEN, 0);
        let mut guard: TruncateOnDrop = TruncateOnDrop {
            target: &mut self.chars,
            len,
        };
        let read: usize = self.inner.read(&mut guard.target[len..])?;
        debug_assert!(read <= CHUNK_LEN);
        let read: usize = read.min(CHUNK_LEN);
        guard.len = len + read;
        Ok(read)
    }

    /// Decodes the first `len` chars as the decoded data to read.
    ///
    /// # Errors
    /// - `InvalidData` if the decoder fails.
    fn decode_chars(&mut self, len: usize) -> io::Result<()> {
        self.decoded.clear();
        self.position = 0;
        self.decoder
            .decode_to_vec(&self.chars[..len], &mut self.decoded)
            .map_err(|error| error.with_offset(self.offset))?;
        self.chars.drain(..len);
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
    use crate::DecodeReader;
    use crate::hex::Hex;
    use std::io::{self, ErrorKind, Read};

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
}
