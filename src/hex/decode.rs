use crate::hex::Hex;
use crate::hex::simd::decode_blocks;
use core::mem::MaybeUninit;

/// Decodes the `data` into the `target` with the `hex` config.
///
/// # Note
/// - The `data` length must be exactly twice the `target` length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn decode(hex: Hex, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(data.len(), target.len() * 2);

    let decoded: usize = decode_blocks(data, target);
    let rest: &[[u8; 2]] = data[decoded..].as_chunks::<2>().0;
    let rest_target: &mut [MaybeUninit<u8>] = &mut target[decoded / 2..];
    for (pair, target) in rest.iter().zip(rest_target.iter_mut()) {
        target.write(hex.decode_byte(*pair));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes the `data`.
    fn decoded(data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); data.len() / 2];
        decode(Hex::LOWER, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Decodes the `data` one pair at a time.
    fn expected(data: &[u8]) -> Vec<u8> {
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|pair: &[u8; 2]| Hex::LOWER.decode_byte(*pair))
            .collect()
    }

    /// Creates `len` pseudo-random bytes, with every byte value after them.
    fn random(len: usize) -> Vec<u8> {
        let mut seed: u32 = 1;
        (0..len)
            .map(|_: usize| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .chain(0..=255)
            .collect()
    }

    /// Creates `len` hex chars in either case.
    fn hex_chars(len: usize) -> Vec<u8> {
        b"0123456789abcdefABCDEF"
            .iter()
            .copied()
            .cycle()
            .take(len)
            .collect()
    }

    #[test]
    fn decodes_data_like_single_pairs() {
        // Every byte value is in the data.
        // So the SIMD decoding must match the scalar one for invalid data too.
        let data: Vec<u8> = random(1024);
        let hex: Vec<u8> = hex_chars(1024);
        for data in [data.as_slice(), hex.as_slice()] {
            // Every even length up to a few blocks, with every tail length.
            // The longer loops of the SSE2 kernel only run on a CPU without AVX2.
            for len in (0..=200).step_by(2) {
                for start in [0, 1, 7] {
                    let data: &[u8] = &data[start..start + len];
                    assert_eq!(decoded(data), expected(data), "data={data:?}");
                }
            }
            assert_eq!(decoded(data), expected(data), "data={data:?}");
        }
    }
}
