use core::any::Any;
use core::fmt::Debug;
use enc::base_32::{Alphabet, Base32};
use enc::base_45::Base45;
use enc::base_64::Base64;
use enc::base_85::Base85;
use enc::hex::Hex;
use enc::percent::{Percent, SpecialSet};
use enc::{
    Case, DecodeReader, EncodeWriter, Error, IncrementalDecoder, IncrementalEncoder, Validator,
};
use std::io::{self, ErrorKind, Read, Write};
use std::sync::LazyLock;

/// The configs to check in parts, with every incremental format.
static INCREMENTAL_CODERS: LazyLock<Vec<Box<dyn IncrementalCoder>>> = LazyLock::new(|| {
    vec![
        Box::new(Hex::LOWER),
        Box::new(Hex::UPPER),
        Box::new(Base32::STANDARD),
        Box::new(Base32::STANDARD.without_padding()),
        Box::new(Base32::HEX),
        Box::new(Base32::CROCKFORD),
        Box::new(
            Base32::new(Alphabet::Crockford, Case::Lower, Some(b'.')).expect("the config is valid"),
        ),
        Box::new(Base32::Z_BASE_32),
        Box::new(Base45),
        Box::new(Base64::STANDARD),
        Box::new(Base64::URL_SAFE),
        Box::new(Base64::new(b'-', b'_', Some(b'.')).expect("the config is valid")),
        Box::new(Base85::Z85),
        Box::new(Base85::ASCII85),
        Box::new(Base85::GIT),
        Box::new(Percent::UNRESERVED),
        Box::new(Percent::FORM),
        Box::new(Percent::new(SpecialSet::from_chars(b" +/"), Case::Lower)),
    ]
});

/// A config that codes data in parts.
///
/// # Note
/// - The `parts` target checks every config alike through it.
trait IncrementalCoder:
    IncrementalEncoder + IncrementalDecoder + Validator + Debug + Any + Send + Sync
{
}

/// A [Write] into a vec that injects short writes, `Interrupted` and `WouldBlock`.
struct FlakyWriter<'a> {
    buf: Vec<u8>,
    sizes: &'a [usize],

    /// The index of the next size.
    index: usize,

    /// The number of calls so far.
    step: usize,
}

/// Responsible for reading the data in parts of the given sizes.
///
/// # Note
/// - It fails with `Interrupted` now and then.
struct Parts<'a> {
    data: &'a [u8],
    sizes: &'a [usize],

    /// The index of the next size.
    index: usize,

    /// The number of calls so far.
    step: usize,
}

impl<C> IncrementalCoder for C where
    C: IncrementalEncoder + IncrementalDecoder + Validator + Debug + Any + Send + Sync
{
}

impl<'a> FlakyWriter<'a> {
    //! Construction

    /// Creates the [FlakyWriter].
    fn new(sizes: &'a [usize]) -> Self {
        Self {
            buf: Vec::default(),
            sizes,
            index: 0,
            step: 0,
        }
    }
}

impl Write for FlakyWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.step += 1;
        match self.step % 7 {
            2 => return Err(io::Error::from(ErrorKind::Interrupted)),
            5 => return Err(io::Error::from(ErrorKind::WouldBlock)),
            _ => {}
        }
        let max: usize = self.sizes[self.index % self.sizes.len()].max(1);
        self.index += 1;
        let len: usize = buf.len().min(max);
        self.buf.extend_from_slice(&buf[..len]);
        Ok(len)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.step += 1;
        match self.step % 5 {
            1 => Err(io::Error::from(ErrorKind::Interrupted)),
            3 => Err(io::Error::from(ErrorKind::WouldBlock)),
            _ => Ok(()),
        }
    }
}

impl Read for Parts<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.step += 1;
        if self.step.is_multiple_of(5) {
            return Err(io::Error::from(ErrorKind::Interrupted));
        }
        let size: usize = self.sizes[self.index % self.sizes.len()];
        self.index += 1;
        let len: usize = self.data.len().min(size).min(buf.len());
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}

/// Gets the configs to check in parts, with every incremental format.
fn incremental_coders() -> &'static [Box<dyn IncrementalCoder>] {
    &INCREMENTAL_CODERS
}

/// Checks that the incremental formats code data in parts the same as at once.
///
/// # Note
/// - The first byte of the `input` gives the number of part sizes. Then come those sizes and the
///   data.
pub fn check_incremental(input: &[u8]) {
    let Some((count, rest)): Option<(&u8, &[u8])> = input.split_first() else {
        return;
    };
    let (sizes, data): (&[u8], &[u8]) = rest.split_at(rest.len().min(*count as usize % 8));
    let sizes: Vec<usize> = match sizes {
        [] => vec![usize::MAX],
        sizes => sizes.iter().map(|size: &u8| *size as usize + 1).collect(),
    };
    for coder in incremental_coders() {
        check_coder(&**coder, &sizes, data);
    }
}

/// Checks that the coder encodes and decodes the data in flaky parts the same as at once.
fn check_coder(coder: &dyn IncrementalCoder, sizes: &[usize], data: &[u8]) {
    let expected: Vec<u8> = coder.encode_as_vec(data);
    let inner: FlakyWriter = FlakyWriter::new(sizes);
    let mut writer: EncodeWriter<&dyn IncrementalCoder, FlakyWriter<'_>> =
        EncodeWriter::new(coder, inner);
    let mut rest: &[u8] = data;
    for (step, size) in sizes.iter().cycle().enumerate() {
        if rest.is_empty() {
            break;
        }
        let (part, after): (&[u8], &[u8]) = rest.split_at(rest.len().min(*size));
        write_part(&mut writer, coder, part);
        if step % 3 == 0 {
            retry_io(|| writer.flush(), coder);
        }
        rest = after;
    }
    retry_io(|| writer.try_finish(), coder);
    let written: Vec<u8> = writer.into_inner().buf;
    assert_eq!(written, expected, "coder={coder:?}");

    check_decode(coder, sizes, &expected);
    check_decode(coder, sizes, data);
}

/// Writes all of the part to the writer.
///
/// # Note
/// - It retries on `Interrupted` and `WouldBlock`.
fn write_part(
    writer: &mut EncodeWriter<&dyn IncrementalCoder, FlakyWriter<'_>>,
    coder: &dyn IncrementalCoder,
    part: &[u8],
) {
    let mut part: &[u8] = part;
    while !part.is_empty() {
        match writer.write(part) {
            Ok(n) => {
                assert!(n > 0, "coder={coder:?} wrote 0 bytes");
                part = &part[n..];
            }
            Err(error)
                if matches!(error.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
            Err(error) => panic!("coder={coder:?} write error={error:?}"),
        }
    }
}

/// Retries the operation on `Interrupted` and `WouldBlock`.
fn retry_io(mut op: impl FnMut() -> io::Result<()>, coder: &dyn IncrementalCoder) {
    loop {
        match op() {
            Ok(()) => return,
            Err(error)
                if matches!(error.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
            Err(error) => panic!("coder={coder:?} io error={error:?}"),
        }
    }
}

/// Checks that [DecodeReader] decodes the data the same as at once.
///
/// # Note
/// - The reads are flaky. The output buffers vary in size.
fn check_decode(coder: &dyn IncrementalCoder, sizes: &[usize], data: &[u8]) {
    let mut decoded: Vec<u8> = Vec::default();
    let result: io::Result<()> = read_in_parts(coder, sizes, data, &mut decoded);
    let valid: bool = coder.is_valid(data);
    let is_percent: bool = (coder as &dyn Any).is::<Percent>();
    match result {
        Ok(()) => {
            if valid || is_percent {
                let expected: Vec<u8> = coder.decode_as_vec(data).expect("the data decodes");
                assert_eq!(decoded, expected, "coder={coder:?}");
            }
        }
        Err(error) => {
            assert!(!valid && !is_percent, "coder={coder:?} error={error:?}");
            check_decode_error(coder, data, &error);
        }
    }
}

/// Reads the data in parts and appends the decoded data to a vec.
///
/// # Errors
/// - Any error of the [DecodeReader] except `Interrupted`. An interrupted read is retried.
///
/// # Note
/// - The parts have the `sizes`.
/// - The decoded bytes are appended even when a read fails.
fn read_in_parts(
    coder: &dyn IncrementalCoder,
    sizes: &[usize],
    data: &[u8],
    decoded: &mut Vec<u8>,
) -> io::Result<()> {
    let parts: Parts = Parts {
        data,
        sizes,
        index: 0,
        step: 0,
    };
    let mut reader: DecodeReader<&dyn IncrementalCoder, Parts<'_>> =
        DecodeReader::new(coder, parts);
    let mut scratch: Vec<u8> = Vec::default();
    let mut read_index: usize = 0;
    loop {
        scratch.resize(sizes[read_index % sizes.len()].clamp(1, 64), 0);
        read_index += 1;
        match reader.read(&mut scratch) {
            Ok(0) => return Ok(()),
            Ok(n) => decoded.extend_from_slice(&scratch[..n]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Checks that the error of a [DecodeReader] wraps an [Error::InvalidEncodedData].
///
/// # Note
/// - The index of the error must be in the `data` if it has one.
fn check_decode_error(coder: &dyn IncrementalCoder, data: &[u8], error: &io::Error) {
    assert_eq!(error.kind(), ErrorKind::InvalidData, "coder={coder:?}");
    let enc_error: &Error = error
        .get_ref()
        .and_then(|error: &(dyn std::error::Error + Send + Sync + 'static)| {
            error.downcast_ref::<Error>()
        })
        .expect("the error wraps an enc error");
    assert!(
        matches!(enc_error, Error::InvalidEncodedData(_)),
        "coder={coder:?} error={enc_error:?}"
    );
    assert!(
        enc_error.index().is_none_or(|i: usize| i < data.len()),
        "coder={coder:?} error={enc_error:?} len={}",
        data.len()
    );
}
