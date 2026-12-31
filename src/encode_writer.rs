use crate::IncrementalEncoder;
use alloc::vec::Vec;
use std::io;
use std::io::Write;

/// Responsible for encoding the data written to it into an inner [Write].
///
/// # Finishing
/// - Only [Self::finish] and [Self::try_finish] write the last bytes and the end of the encoded
///   data.
/// - The last bytes are fewer than a block.
/// - [Self::flush] flushes what was encoded so far. It doesn't flush the last bytes.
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

    /// The bytes after the last whole block. They are not encoded yet.
    last: Vec<u8>,

    encoded: Vec<u8>,

    /// The number of `encoded` bytes that were written to the inner write.
    position: usize,
}

impl<E, W> EncodeWriter<E, W> {
    //! Constants

    /// The most bytes a write encodes. A bigger write is encoded in parts.
    const CHUNK_LEN: usize = 8 * 1024;
}

impl<E, W> EncodeWriter<E, W>
where
    E: IncrementalEncoder,
    W: Write,
{
    //! Construction

    /// Creates the [EncodeWriter].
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
    /// # Note
    /// - Call [Self::try_finish] first to retry finishing before taking the inner write.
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

    /// Writes the rest of the encoded data and flushes the inner write.
    ///
    /// # Errors
    /// - Any error of the inner write.
    ///
    /// # Note
    /// - Unlike [Self::finish], this keeps the writer on error to retry on `WouldBlock`.
    /// - The inner write can then be taken with [Self::into_inner].
    pub fn try_finish(&mut self) -> io::Result<()> {
        self.write_pending()?;
        if !self.finished {
            let _: bool = self.start();
            self.encoder.encode_end(&self.last, &mut self.encoded);
            self.last.clear();
            self.finished = true;
        }
        self.write_pending()?;
        self.inner.flush()
    }

    /// Writes the rest of the encoded data, flushes the inner write and gets it.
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

    /// Gets the block length of the encoder.
    ///
    /// # Panics
    /// - If the block length is `0`.
    fn block_len(&self) -> usize {
        let block_len: usize = self.encoder.block_len();
        assert!(block_len > 0, "block length must be greater than 0");
        block_len
    }

    /// Gets the most bytes a write encodes.
    ///
    /// # Note
    /// - The bytes are whole blocks of the `block_len`.
    fn chunk_len(&self, block_len: usize) -> usize {
        (Self::CHUNK_LEN / block_len).max(1) * block_len
    }

    /// Appends the start of the encoded data once and checks if it was already appended.
    fn start(&mut self) -> bool {
        let was_started: bool = self.started;
        if !self.started {
            self.encoder.encode_start(&mut self.encoded);
            self.started = true;
        }
        was_started
    }

    /// Encodes the start of the buffer as blocks and gets how many bytes it encoded or kept.
    ///
    /// # Note
    /// - A `buf` shorter than a block is kept as the last bytes.
    fn write_blocks(&mut self, buf: &[u8]) -> io::Result<usize> {
        let block_len: usize = self.block_len();
        if buf.len() < block_len {
            self.last.extend_from_slice(buf);
            return Ok(buf.len());
        }
        let len: usize = buf.len().min(self.chunk_len(block_len)) / block_len * block_len;
        let was_started: bool = self.start();
        self.encoder.encode_blocks(&buf[..len], &mut self.encoded);
        self.write_encoded(was_started)?;
        Ok(len)
    }

    /// Fills the last bytes to a block, encodes it and gets how many bytes it took of the buffer.
    ///
    /// # Note
    /// - Any full blocks that follow in the `buf` are encoded along with it.
    /// - A `buf` that doesn't fill the block is only added to the last bytes.
    fn fill_last(&mut self, buf: &[u8]) -> io::Result<usize> {
        let missing: usize = self.block_len() - self.last.len();
        if buf.len() < missing {
            self.last.extend_from_slice(buf);
            return Ok(buf.len());
        }
        let original_len: usize = self.last.len();
        self.last.extend_from_slice(&buf[..missing]);
        match self.encode_last(&buf[missing..]) {
            Ok(extra) => {
                self.last.clear();
                Ok(missing + extra)
            }
            Err(error) => {
                self.last.truncate(original_len);
                Err(error)
            }
        }
    }

    /// Encodes the full last bytes with more blocks and gets how many bytes the blocks have.
    ///
    /// # Note
    /// - The blocks are the whole blocks at the start of the `rest`.
    fn encode_last(&mut self, rest: &[u8]) -> io::Result<usize> {
        let block_len: usize = self.block_len();
        let max_extra: usize = self.chunk_len(block_len).saturating_sub(block_len);
        let extra: usize = rest.len().min(max_extra) / block_len * block_len;
        let was_started: bool = self.start();
        self.encoder.encode_blocks(&self.last, &mut self.encoded);
        if extra > 0 {
            self.encoder
                .encode_blocks(&rest[..extra], &mut self.encoded);
        }
        self.write_encoded(was_started)?;
        Ok(extra)
    }

    /// Writes the newly encoded bytes to the inner write.
    ///
    /// # Errors
    /// - Any error of the inner write.
    ///
    /// # Note
    /// - The encoding is undone if none of the bytes were written. The write can then be retried.
    fn write_encoded(&mut self, was_started: bool) -> io::Result<()> {
        if let Err(error) = self.write_pending()
            && self.position == 0
        {
            self.encoded.clear();
            self.started = was_started;
            return Err(error);
        }
        Ok(())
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
    use super::*;
    use crate::base_85::Base85;
    use std::io::ErrorKind;

    /// A writer that writes at most `step` bytes per call.
    ///
    /// # Note
    /// - While `flaky`, it fails with `WouldBlock` on alternating calls.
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

    /// Writes the data in parts of 3 bytes.
    ///
    /// # Note
    /// - It retries on `WouldBlock`.
    fn write_in_parts(writer: &mut EncodeWriter<Base85, FlakyWriter>, data: &[u8]) {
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
    }

    /// Flushes and finishes a writer.
    ///
    /// # Note
    /// - It retries on `WouldBlock`.
    fn finish(writer: &mut EncodeWriter<Base85, FlakyWriter>, step: usize) {
        while let Err(e) = writer.flush() {
            assert_eq!(e.kind(), ErrorKind::WouldBlock, "step={step}");
        }
        while let Err(e) = writer.try_finish() {
            assert_eq!(e.kind(), ErrorKind::WouldBlock, "step={step}");
        }
    }

    #[test]
    fn retries_partial_and_failed_writes() {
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
                write_in_parts(&mut writer, data);
                finish(&mut writer, step);
                let error_kind: ErrorKind = writer
                    .write(b"x")
                    .expect_err("the writer is finished")
                    .kind();
                assert_eq!(
                    error_kind,
                    ErrorKind::InvalidInput,
                    "step={step} start_failing={start_failing}"
                );
                let inner: FlakyWriter = writer.into_inner();
                let expected: Vec<u8> = Base85::ASCII85.encode_as_vec(data);
                assert_eq!(
                    inner.written, expected,
                    "step={step} start_failing={start_failing}"
                );
            }
        }
    }
}
