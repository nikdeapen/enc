use crate::Decoder;
use crate::test::test_coder;
use alloc::vec::Vec;

/// Tests the functions of a [Decoder].
pub fn test_decoder<E, I, O>(decoder: &E, test_cases: &[(I, O)])
where
    E: Decoder,
    I: AsRef<[u8]>,
    O: AsRef<[u8]>,
{
    test_coder(
        test_cases,
        |input: &[u8]| decoder.decoded_len(input),
        |input: &[u8], output: &mut [u8]| decoder.decode_to_slice(input, output),
        |input: &[u8], output: &mut Vec<u8>| decoder.decode_to_vec(input, output),
        |input: &[u8]| decoder.decode_as_vec(input),
    )
}
