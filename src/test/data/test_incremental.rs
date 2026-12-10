use crate::test::data::util::next_byte;
use crate::test::hex;
use crate::{DecodeReader, EncodeWriter, Error, IncrementalDecoder, IncrementalEncoder, Validator};
use alloc::vec::Vec;
use std::io::{Read, Write};

/// The sizes of the writes & reads, from a byte at a time to more than the parts of the writer & the reader.
const STEPS: [usize; 6] = [1, 2, 3, 7, 1000, usize::MAX];

/// Tests that the `coder` encodes data written in parts & decodes data read in parts the same as at once, for all data lengths below `max_len` & a long length.
pub fn test_incremental<C>(coder: &C, max_len: usize)
where
    C: IncrementalEncoder + IncrementalDecoder + Validator,
{
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    for len in (0..max_len).chain([9_000]) {
        let data: Vec<u8> = (0..len).map(|_| next_byte(&mut seed)).collect();
        let expected: Vec<u8> = coder.encode_as_vec(&data);
        for step in STEPS {
            let mut writer: EncodeWriter<&C, Vec<u8>> = EncodeWriter::new(coder, Vec::default());
            for part in data.chunks(step.min(data.len()).max(1)) {
                writer.write_all(part).unwrap();
            }
            let encoded: Vec<u8> = writer.finish().unwrap();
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

/// Tests that the `decoder` decodes each of the valid `inputs` read in parts the same as at once, & the invalid ones without a panic.
pub fn test_incremental_decoder<D, I>(decoder: &D, inputs: &[I])
where
    D: IncrementalDecoder + Validator,
    I: AsRef<[u8]>,
{
    for input in inputs {
        let input: &[u8] = input.as_ref();
        let expected: Option<Vec<u8>> = decoder.decode_as_vec(input).ok();
        for step in STEPS {
            let parts: Parts = Parts { data: input, step };
            let mut reader: DecodeReader<&D, Parts> = DecodeReader::new(decoder, parts);
            let mut decoded: Vec<u8> = Vec::default();
            let result: Result<usize, Error> =
                reader.read_to_end(&mut decoded).map_err(Error::from);
            if decoder.is_valid(input) {
                let decoded: Option<Vec<u8>> = result.ok().map(|_| decoded);
                assert_eq!(decoded, expected, "step={step} input={}", hex(input));
            }
        }
    }
}

/// Responsible for reading the `data` at most `step` bytes at a time.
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
