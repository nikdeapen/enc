use crate::test::{hex, next_byte};
use crate::{DecodeReader, EncodeWriter, IncrementalDecoder, IncrementalEncoder, Validator};
use alloc::vec::Vec;
use std::io::{Read, Write};

/// The sizes of the writes and reads.
///
/// # Note
/// - They go from a byte at a time to more than the parts of the writer and the reader.
const STEPS: [usize; 6] = [1, 2, 3, 7, 1000, usize::MAX];

/// Responsible for reading data in parts.
///
/// # Note
/// - A part has at most `step` bytes.
struct Parts<'a> {
    data: &'a [u8],
    step: usize,
}

impl Read for Parts<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len: usize = self.data.len().min(self.step).min(buf.len());
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}

/// Tests that a coder codes data in parts the same as at once.
///
/// # Note
/// - The data is written in parts to encode it and read in parts to decode it.
/// - The data has every length below `max_len` and a long length.
pub fn test_incremental<C>(coder: &C, max_len: usize)
where
    C: IncrementalEncoder + IncrementalDecoder + Validator,
{
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    for len in (0..max_len).chain([9_000]) {
        let data: Vec<u8> = (0..len).map(|_: usize| next_byte(&mut seed)).collect();
        let expected: Vec<u8> = coder.encode_as_vec(&data);
        for step in STEPS {
            let encoded: Vec<u8> = encode_in_parts(coder, &data, step);
            assert_eq!(
                encoded,
                expected,
                "len={len} step={step} data={}",
                hex(&data)
            );
        }
        test_incremental_decoder(coder, &[expected]);
    }
}

/// Encodes the data by writing it in parts.
///
/// # Note
/// - A part has at most `step` bytes.
fn encode_in_parts<E>(encoder: &E, data: &[u8], step: usize) -> Vec<u8>
where
    E: IncrementalEncoder,
{
    let mut writer: EncodeWriter<&E, Vec<u8>> = EncodeWriter::new(encoder, Vec::default());
    for part in data.chunks(step.min(data.len()).max(1)) {
        writer.write_all(part).expect("the vec takes every write");
    }
    writer.finish().expect("the vec takes every write")
}

/// Tests that a decoder decodes valid data in parts the same as at once.
///
/// # Note
/// - An invalid input only has to decode without a panic.
pub fn test_incremental_decoder<D, I>(decoder: &D, test_cases: &[I])
where
    D: IncrementalDecoder + Validator,
    I: AsRef<[u8]>,
{
    for input in test_cases {
        let input: &[u8] = input.as_ref();
        let expected: Option<Vec<u8>> = decoder.decode_as_vec(input).ok();
        for step in STEPS {
            let decoded: std::io::Result<Vec<u8>> = decode_in_parts(decoder, input, step);
            if decoder.is_valid(input) {
                assert_eq!(decoded.ok(), expected, "step={step} input={}", hex(input));
            }
        }
    }
}

/// Decodes the input by reading it in parts.
///
/// # Errors
/// - Any error of the [DecodeReader].
///
/// # Note
/// - A part has at most `step` bytes.
fn decode_in_parts<D>(decoder: &D, input: &[u8], step: usize) -> std::io::Result<Vec<u8>>
where
    D: IncrementalDecoder,
{
    let parts: Parts = Parts { data: input, step };
    let mut reader: DecodeReader<&D, Parts> = DecodeReader::new(decoder, parts);
    let mut decoded: Vec<u8> = Vec::default();
    reader.read_to_end(&mut decoded)?;
    Ok(decoded)
}
