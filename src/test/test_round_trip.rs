use crate::test::{hex, next_byte};
use crate::{Decoder, Encoder};
use alloc::vec::Vec;

/// Tests that a decoder decodes what an encoder encodes.
///
/// # Note
/// - The data has every length below `max_len`.
pub fn test_round_trip<E, D>(encoder: &E, decoder: &D, max_len: usize)
where
    E: Encoder,
    D: Decoder,
{
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    for len in 0..max_len {
        let data: Vec<u8> = (0..len).map(|_: usize| next_byte(&mut seed)).collect();

        let encoded: Vec<u8> = encoder.encode_as_vec(&data);
        let decoded: Vec<u8> = decoder
            .decode_as_vec(encoded.as_slice())
            .expect("the data is valid");

        assert_eq!(decoded, data, "len={len} data={}", hex(&data));
    }
}
