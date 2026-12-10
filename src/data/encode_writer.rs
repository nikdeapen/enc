use crate::IncrementalEncoder;
use alloc::vec::Vec;
use std::io;
use std::io::Write;

/// The most bytes a write encodes, so a big write is encoded in parts.
const CHUNK_LEN: usize = 8 * 1024;

/// Responsible for encoding the data written to it & writing the encoded data to an inner `Write`, a part at a time.
///
/// # Finishing
/// The last bytes, fewer than a block, & what ends the encoded data are only written by `finish`.
///
/// A `flush` flushes what was encoded so far, but not the last bytes.
///
/// # Examples
/// ```
/// use enc::EncodeWriter;
/// use enc::base_64::Base64;
/// use std::io::Write;
///
/// let mut writer: EncodeWriter<Base64, Vec<u8>> = EncodeWriter::new(Base64::STANDARD, Vec::default());
/// writer.write_all(b"Hello, ")?;
/// writer.write_all(b"World!")?;
///
/// let encoded: Vec<u8> = writer.finish()?;
/// assert_eq!(encoded, b"SGVsbG8sIFdvcmxkIQ==");
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug)]
pub struct EncodeWriter<E, W> {
    encoder: E,
    inner: W,
    started: bool,
    last: Vec<u8>,
    encoded: Vec<u8>,
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Construction

    /// Creates an encode writer that encodes with the `encoder` & writes the encoded data to the `inner` write.
    #[must_use]
    pub fn new(encoder: E, inner: W) -> Self {
        Self {
            encoder,
            inner,
            started: false,
            last: Vec::default(),
            encoded: Vec::default(),
        }
    }
}

impl<E, W> EncodeWriter<E, W> {
    //! Properties

    /// Gets the encoder.
    #[must_use]
    pub const fn encoder(&self) -> &E {
        &self.encoder
    }

    /// Gets the inner write.
    #[must_use]
    pub const fn inner(&self) -> &W {
        &self.inner
    }
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Finishing

    /// Writes the encoded last bytes & what ends the encoded data, & flushes the inner write.
    ///
    /// Returns the inner write.
    ///
    /// # Errors
    /// - Any error of the inner write.
    pub fn finish(mut self) -> io::Result<W> {
        self.encoded.clear();
        if !self.started {
            self.encoder.encode_start(&mut self.encoded);
        }
        self.encoder.encode_end(&self.last, &mut self.encoded);
        self.inner.write_all(&self.encoded)?;
        self.inner.flush()?;
        Ok(self.inner)
    }
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Encoding

    /// Encodes the start of the `buf` as blocks, or keeps it as the last bytes if it is shorter than a block.
    ///
    /// Returns the number of bytes of the `buf` that were encoded or kept.
    fn write_blocks(&mut self, buf: &[u8]) -> io::Result<usize> {
        let block_len: usize = self.encoder.block_len();
        if buf.len() < block_len {
            self.last.extend_from_slice(buf);
            return Ok(buf.len());
        }
        let chunk_len: usize = (CHUNK_LEN / block_len).max(1) * block_len;
        let len: usize = buf.len().min(chunk_len) / block_len * block_len;
        self.write_encoded(&buf[..len])?;
        Ok(len)
    }

    /// Fills the last bytes to a block with the start of the `buf`, & encodes the block once it is whole.
    ///
    /// Returns the number of bytes of the `buf` that were added to the last bytes.
    fn fill_last(&mut self, buf: &[u8]) -> io::Result<usize> {
        let missing: usize = self.encoder.block_len() - self.last.len();
        if buf.len() < missing {
            self.last.extend_from_slice(buf);
            return Ok(buf.len());
        }
        let mut block: Vec<u8> = self.last.clone();
        block.extend_from_slice(&buf[..missing]);
        self.write_encoded(&block)?;
        self.last.clear();
        Ok(missing)
    }

    /// Encodes the whole `blocks`, after the start if it was not written yet, & writes them to the inner write.
    fn write_encoded(&mut self, blocks: &[u8]) -> io::Result<()> {
        self.encoded.clear();
        if !self.started {
            self.encoder.encode_start(&mut self.encoded);
        }
        self.encoder.encode_blocks(blocks, &mut self.encoded);
        self.inner.write_all(&self.encoded)?;
        self.started = true;
        Ok(())
    }
}

impl<E, W> Write for EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.last.is_empty() {
            self.write_blocks(buf)
        } else {
            self.fill_last(buf)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
