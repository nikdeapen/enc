use core::arch::aarch64::{
    uint8x16_t, uint8x16x2_t, vandq_u8, vdupq_n_u8, vld1q_u8, vld2q_u8, vmlaq_u8, vorrq_u8,
    vqtbl1q_u8, vshlq_n_u8, vshrq_n_u8, vst1q_u8, vst2q_u8,
};
use core::mem::MaybeUninit;

/// Encodes the full 16-byte blocks of the `data` into the `target` with the hex `chars`.
///
/// Returns the number of `data` bytes encoded.
///
/// # Note
/// - The `target` must hold at least twice the `data` length.
#[inline]
pub(crate) fn encode_blocks(
    chars: &[u8; 16],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { encode_blocks_neon(chars, data, target) }
}

/// The `encode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn encode_blocks_neon(chars: &[u8; 16], data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(target.len() >= data.len() * 2);

    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    let targets: &mut [[MaybeUninit<u8>; 32]] = target.as_chunks_mut::<32>().0;
    // SAFETY: The `chars` are 16 bytes.
    let table: uint8x16_t = unsafe { vld1q_u8(chars.as_ptr()) };
    let mask: uint8x16_t = vdupq_n_u8(0x0F);

    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        // SAFETY: The `block` is 16 bytes.
        let bytes: uint8x16_t = unsafe { vld1q_u8(block.as_ptr()) };
        let high: uint8x16_t = vqtbl1q_u8(table, vshrq_n_u8::<4>(bytes));
        let low: uint8x16_t = vqtbl1q_u8(table, vandq_u8(bytes, mask));
        // SAFETY: The `target` is 32 bytes, and the store interleaves the 16 high & 16 low chars.
        unsafe { vst2q_u8(target.as_mut_ptr().cast::<u8>(), uint8x16x2_t(high, low)) };
    }

    blocks.len().min(targets.len()) * 16
}

/// Decodes the full 32-byte blocks of the `data` into the `target`.
///
/// Returns the number of `data` bytes decoded.
///
/// # Note
/// - The `target` must hold at least half the `data` length.
/// - Each char is decoded like `Hex::decode_byte` decodes it, so invalid data decodes the same as the scalar decoding.
#[inline]
pub(crate) fn decode_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { decode_blocks_neon(data, target) }
}

/// The `decode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(target.len() * 2 >= data.len());

    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    let targets: &mut [[MaybeUninit<u8>; 16]] = target.as_chunks_mut::<16>().0;
    let mask: uint8x16_t = vdupq_n_u8(0x0F);
    let nine: uint8x16_t = vdupq_n_u8(9);

    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        // SAFETY: The `block` is 32 bytes, and the load splits it into the 16 high & 16 low chars.
        let chars: uint8x16x2_t = unsafe { vld2q_u8(block.as_ptr()) };
        let high: uint8x16_t = vmlaq_u8(vandq_u8(chars.0, mask), vshrq_n_u8::<6>(chars.0), nine);
        let low: uint8x16_t = vmlaq_u8(vandq_u8(chars.1, mask), vshrq_n_u8::<6>(chars.1), nine);
        let bytes: uint8x16_t = vorrq_u8(vshlq_n_u8::<4>(high), low);
        // SAFETY: The `target` is 16 bytes.
        unsafe { vst1q_u8(target.as_mut_ptr().cast::<u8>(), bytes) };
    }

    blocks.len().min(targets.len()) * 32
}
