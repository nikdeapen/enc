use crate::hex::Hex;
use crate::hex::simd::encode_blocks;
use core::mem::MaybeUninit;

/// Encodes the `data` into the `target` with the `hex` config.
///
/// # Note
/// - The `target` length must be exactly twice the `data` length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(hex: Hex, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), data.len() * 2);

    let encoded: usize = encode_blocks(hex.chars(), data, target);
    let rest: &[u8] = &data[encoded..];
    let rest_target: &mut [[MaybeUninit<u8>; 2]] = target[encoded * 2..].as_chunks_mut::<2>().0;
    for (b, target) in rest.iter().zip(rest_target.iter_mut()) {
        let [high, low]: [u8; 2] = hex.encode_byte(*b);
        target[0].write(high);
        target[1].write(low);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes the `data` with the `hex` config.
    fn encoded(hex: Hex, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); data.len() * 2];
        encode(hex, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Encodes the `data` one byte at a time with the `hex` config.
    fn expected(hex: Hex, data: &[u8]) -> Vec<u8> {
        data.iter().flat_map(|b: &u8| hex.encode_byte(*b)).collect()
    }

    #[test]
    fn encodes_data_like_single_bytes() {
        let data: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        for hex in [Hex::LOWER, Hex::UPPER] {
            // Every length up to a few blocks, with every tail length.
            // The longer loops of the SSE2 kernel only run on a CPU without AVX2.
            for len in 0..=100 {
                for start in [0, 1, 7] {
                    let data: &[u8] = &data[start..start + len];
                    assert_eq!(
                        encoded(hex, data),
                        expected(hex, data),
                        "hex={hex:?} len={len} start={start}"
                    );
                }
            }
            assert_eq!(encoded(hex, &data), expected(hex, &data), "hex={hex:?}");
        }
    }
}
