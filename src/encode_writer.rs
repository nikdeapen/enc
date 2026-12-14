use crate::IncrementalEncoder;
use alloc::vec::Vec;
use std::io;
use std::io::Write;

/// The most bytes a write encodes, so a big write is encoded in parts.
const CHUNK_LEN: usize = 8 * 1024;

/// Responsible for encoding the data written to it, a part at a time, into an inner `Write`.
///
/// # Finishing
/// The last bytes, fewer than a block, and what ends the encoded data are only written by `finish`.
///
/// A `flush` flushes what was encoded so far, but not the last bytes.
///
/// # Examples
/// ```
/// use enc::EncodeWriter;
/// use enc::base_64::Base64;
/// use std::io::Write;
///
/// let mut writer: EncodeWriter<Base64, Vec<u8>> =
///     EncodeWriter::new(Base64::STANDARD, Vec::default());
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
    finished: bool,
    last: Vec<u8>,
    encoded: Vec<u8>,
    position: usize,
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Construction

    /// Creates an encode writer that encodes with the `encoder` and writes to the `inner` write.
    #[must_use]
    pub fn new(encoder: E, inner: W) -> Self {
        Self {
            encoder,
            inner,
            started: false,
            finished: false,
            last: Vec::default(),
            encoded: Vec::default(),
            position: 0,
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

    /// Converts the encode writer into its inner write without finishing or flushing it.
    ///
    /// Call [try_finish](Self::try_finish) first to retry finishing before taking the inner write.
    #[must_use]
    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Finishing

    /// Writes the encoded last bytes and what ends the encoded data, and flushes the inner write.
    ///
    /// Unlike [finish](Self::finish), this keeps the writer on error to retry on `WouldBlock`.
    ///
    /// The inner write can then be taken with [into_inner](Self::into_inner).
    ///
    /// # Errors
    /// - Any error of the inner write.
    pub fn try_finish(&mut self) -> io::Result<()> {
        self.write_pending()?;
        if !self.finished {
            if !self.started {
                self.encoder.encode_start(&mut self.encoded);
                self.started = true;
            }
            self.encoder.encode_end(&self.last, &mut self.encoded);
            self.last.clear();
            self.finished = true;
        }
        self.write_pending()?;
        self.inner.flush()
    }

    /// Writes the encoded last bytes and what ends the encoded data, and flushes the inner write.
    ///
    /// Returns the inner write.
    ///
    /// # Errors
    /// - Any error of the inner write.
    pub fn finish(mut self) -> io::Result<W> {
        self.try_finish()?;
        Ok(self.inner)
    }
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Encoding

    /// Encodes the start of the `buf` as blocks.
    ///
    /// A `buf` shorter than a block is kept as the last bytes.
    ///
    /// Returns the number of bytes of the `buf` that were encoded or kept.
    fn write_blocks(&mut self, buf: &[u8]) -> io::Result<usize> {
        let block_len: usize = self.encoder.block_len();
        assert!(block_len > 0, "block length must be greater than 0");
        if buf.len() < block_len {
            self.last.extend_from_slice(buf);
            return Ok(buf.len());
        }
        let chunk_len: usize = (CHUNK_LEN / block_len).max(1) * block_len;
        let len: usize = buf.len().min(chunk_len) / block_len * block_len;
        let was_started: bool = self.started;
        if !self.started {
            self.encoder.encode_start(&mut self.encoded);
            self.started = true;
        }
        self.encoder.encode_blocks(&buf[..len], &mut self.encoded);
        if let Err(error) = self.write_pending()
            && self.position == 0
        {
            self.encoded.clear();
            self.started = was_started;
            return Err(error);
        }
        Ok(len)
    }

    /// Fills the last bytes to a block with the start of the `buf`, and encodes it.
    ///
    /// Any full blocks that follow in the `buf` are encoded along with it.
    ///
    /// Returns the number of bytes of the `buf` that were encoded or added to the last bytes.
    fn fill_last(&mut self, buf: &[u8]) -> io::Result<usize> {
        let block_len: usize = self.encoder.block_len();
        assert!(block_len > 0, "block length must be greater than 0");
        let missing: usize = block_len - self.last.len();
        if buf.len() < missing {
            self.last.extend_from_slice(buf);
            return Ok(buf.len());
        }
        let original_len: usize = self.last.len();
        self.last.extend_from_slice(&buf[..missing]);
        let rest: &[u8] = &buf[missing..];
        let chunk_len: usize = (CHUNK_LEN / block_len).max(1) * block_len;
        let extra: usize =
            rest.len().min(chunk_len.saturating_sub(block_len)) / block_len * block_len;
        let was_started: bool = self.started;
        if !self.started {
            self.encoder.encode_start(&mut self.encoded);
            self.started = true;
        }
        self.encoder.encode_blocks(&self.last, &mut self.encoded);
        if extra > 0 {
            self.encoder
                .encode_blocks(&rest[..extra], &mut self.encoded);
        }
        if let Err(error) = self.write_pending()
            && self.position == 0
        {
            self.last.truncate(original_len);
            self.encoded.clear();
            self.started = was_started;
            return Err(error);
        }
        self.last.clear();
        Ok(missing + extra)
    }

    /// Writes any pending encoded bytes to the inner write.
    fn write_pending(&mut self) -> io::Result<()> {
        while self.position < self.encoded.len() {
            match self.inner.write(&self.encoded[self.position..]) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "failed to write whole buffer",
                    ));
                }
                Ok(written) => self.position += written,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        self.encoded.clear();
        self.position = 0;
        Ok(())
    }
}

impl<E, W> Write for EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.finished {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the encode writer is already finished",
            ));
        }
        self.write_pending()?;
        if self.last.is_empty() {
            self.write_blocks(buf)
        } else {
            self.fill_last(buf)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.write_pending()?;
        self.inner.flush()
    }
}

#[cfg(all(test, feature = "base-85"))]
mod tests {
    use crate::EncodeWriter;
    use crate::base_85::Base85;
    use std::io::{self, ErrorKind, Write};

    /// A writer that writes at most `step` bytes per call.
    ///
    /// While `flaky`, it fails with `WouldBlock` on alternating calls.
    struct FlakyWriter {
        step: usize,
        flaky: bool,
        fail_next: bool,
        written: Vec<u8>,
    }

    impl Write for FlakyWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.flaky {
                self.fail_next = !self.fail_next;
                if self.fail_next {
                    return Err(io::Error::from(ErrorKind::WouldBlock));
                }
            }
            let len: usize = buf.len().min(self.step);
            self.written.extend_from_slice(&buf[..len]);
            Ok(len)
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.flaky {
                self.fail_next = !self.fail_next;
                if self.fail_next {
                    return Err(io::Error::from(ErrorKind::WouldBlock));
                }
            }
            Ok(())
        }
    }

    #[test]
    fn partial_write_and_retry() {
        let data: &[u8] = b"Hello, World!";
        for step in [1, 2, 3] {
            for start_failing in [false, true] {
                let inner: FlakyWriter = FlakyWriter {
                    step,
                    flaky: true,
                    fail_next: !start_failing,
                    written: Vec::default(),
                };
                let mut writer: EncodeWriter<Base85, FlakyWriter> =
                    EncodeWriter::new(Base85::ASCII85, inner);
                for chunk in data.chunks(3) {
                    let mut rest: &[u8] = chunk;
                    while !rest.is_empty() {
                        match writer.write(rest) {
                            Ok(n) => rest = &rest[n..],
                            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                            Err(e) => panic!("unexpected error: {e}"),
                        }
                    }
                }
                while let Err(e) = writer.flush() {
                    assert_eq!(e.kind(), ErrorKind::WouldBlock, "step={step}");
                }
                while let Err(e) = writer.try_finish() {
                    assert_eq!(e.kind(), ErrorKind::WouldBlock, "step={step}");
                }
                assert_eq!(
                    writer.write(b"x").unwrap_err().kind(),
                    ErrorKind::InvalidInput,
                    "step={step}"
                );
                let inner: FlakyWriter = writer.into_inner();
                assert_eq!(
                    inner.written,
                    Base85::ASCII85.encode_as_vec(data),
                    "step={step} start_failing={start_failing}"
                );
            }
        }
    }
}
