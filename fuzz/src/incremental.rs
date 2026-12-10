use core::fmt::Debug;
use enc::base_32::Base32;
use enc::base_45::Base45;
use enc::base_64::Base64;
use enc::base_85::Base85;
use enc::hex::Hex;
use enc::percent::Percent;
use enc::{DecodeReader, EncodeWriter, IncrementalDecoder, IncrementalEncoder, Validator};
use std::io::{Read, Write};

/// A config that codes data in parts, so the incremental target can check every config alike.
pub trait IncrementalCoder: IncrementalEncoder + IncrementalDecoder + Validator + Debug {}

impl<C> IncrementalCoder for C where C: IncrementalEncoder + IncrementalDecoder + Validator + Debug {}

/// Gets every config of every incremental format.
pub fn incremental_coders() -> Vec<Box<dyn IncrementalCoder>> {
    vec![
        Box::new(Hex::LOWER),
        Box::new(Base32::STANDARD),
        Box::new(Base32::HEX),
        Box::new(Base32::CROCKFORD),
        Box::new(Base32::Z_BASE_32),
        Box::new(Base45),
        Box::new(Base64::STANDARD),
        Box::new(Base64::URL_SAFE),
        Box::new(Base85::Z85),
        Box::new(Base85::ASCII85),
        Box::new(Base85::GIT),
        Box::new(Percent::UNRESERVED),
        Box::new(Percent::FORM),
    ]
}

/// Checks every incremental config with the fuzz `input`: a byte with the number of part sizes, the part sizes & then the data.
pub fn check_incremental(input: &[u8]) {
    let Some((count, rest)): Option<(&u8, &[u8])> = input.split_first() else {
        return;
    };
    let (sizes, data): (&[u8], &[u8]) = rest.split_at(rest.len().min(*count as usize % 8));
    let sizes: Vec<usize> = match sizes {
        [] => vec![usize::MAX],
        sizes => sizes.iter().map(|size| *size as usize + 1).collect(),
    };
    for coder in incremental_coders() {
        check_coder(&*coder, &sizes, data);
    }
}

/// Checks that the `coder` encodes the `data` written in parts of the `sizes` the same as at once, & decodes the encoded data & the `data` itself read in parts the same as at once.
fn check_coder(coder: &dyn IncrementalCoder, sizes: &[usize], data: &[u8]) {
    let expected: Vec<u8> = coder.encode_as_vec(data);
    let mut writer: EncodeWriter<&dyn IncrementalCoder, Vec<u8>> =
        EncodeWriter::new(coder, Vec::default());
    let mut rest: &[u8] = data;
    for size in sizes.iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (part, after): (&[u8], &[u8]) = rest.split_at(rest.len().min(*size));
        writer.write_all(part).unwrap();
        rest = after;
    }
    assert_eq!(writer.finish().unwrap(), expected, "coder={coder:?}");
    check_decode(coder, sizes, &expected);
    check_decode(coder, sizes, data);
}

/// Checks that the `coder` decodes the `data` read in parts of the `sizes` the same as at once, when it is valid.
fn check_decode(coder: &dyn IncrementalCoder, sizes: &[usize], data: &[u8]) {
    let parts: Parts = Parts {
        data,
        sizes,
        index: 0,
    };
    let mut reader: DecodeReader<&dyn IncrementalCoder, Parts> = DecodeReader::new(coder, parts);
    let mut decoded: Vec<u8> = Vec::default();
    let result: std::io::Result<usize> = reader.read_to_end(&mut decoded);
    if coder.is_valid(data) {
        let expected: Vec<u8> = coder.decode_as_vec(data).unwrap();
        assert!(result.is_ok(), "coder={coder:?} result={result:?}");
        assert_eq!(decoded, expected, "coder={coder:?}");
    }
}

/// Responsible for reading the `data` in parts of the `sizes`, in turn.
struct Parts<'a> {
    data: &'a [u8],
    sizes: &'a [usize],
    index: usize,
}

impl Read for Parts<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let size: usize = self.sizes[self.index % self.sizes.len()];
        self.index += 1;
        let len: usize = self.data.len().min(size).min(buf.len());
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}
