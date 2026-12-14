use core::arch::aarch64::{
    uint8x8_t, uint8x8x2_t, uint8x16_t, uint8x16x2_t, vand_u8, vandq_u8, vcreate_u8, vdup_n_u8,
    vdupq_n_u8, vget_lane_u32, vld1_u8, vld1q_u8, vld2_u8, vld2q_u8, vmla_u8, vmlaq_u8, vorr_u8,
    vorrq_u8, vqtbl1_u8, vqtbl1q_u8, vreinterpret_u32_u8, vshl_n_u8, vshlq_n_u8, vshr_n_u8,
    vshrq_n_u8, vst1_u8, vst1q_u8, vst2_u8, vst2q_u8, vuzp1_u8, vuzp2_u8, vzip1_u8,
};
use core::mem::MaybeUninit;

/// Encodes the `data` into the `target` with the hex `chars`.
///
/// Returns the number of `data` bytes encoded.
/// It is all of them, or none if there are fewer than 4.
///
/// # Note
/// - The `target` must hold at least twice the `data` length.
/// - The full 16-byte blocks are encoded, and then the last 16 bytes, which overlap them.
/// - Shorter data is encoded as 2 overlapping blocks of 8 or 4 bytes.
/// - So the scalar code encodes at most 3 bytes.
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

    // SAFETY: The `chars` are 16 bytes.
    let table: uint8x16_t = unsafe { vld1q_u8(chars.as_ptr()) };
    let len: usize = data.len();
    match len {
        16.. => encode_full_blocks(table, data, target),
        8.. => {
            encode_8(table, data, target);
            if len > 8 {
                encode_8(table, &data[len - 8..], &mut target[(len - 8) * 2..]);
            }
        }
        4.. => {
            encode_4(table, data, target);
            if len > 4 {
                encode_4(table, &data[len - 4..], &mut target[(len - 4) * 2..]);
            }
        }
        _ => return 0,
    }
    len
}

/// Encodes the full 16-byte blocks of the `data` into the `target`, and then the last 16 bytes.
///
/// The `table` holds the hex chars.
#[inline]
#[target_feature(enable = "neon")]
fn encode_full_blocks(table: uint8x16_t, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    let targets: &mut [[MaybeUninit<u8>; 32]] = target.as_chunks_mut::<32>().0;
    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        encode_16(table, block, target);
    }
    let len: usize = data.len();
    if !len.is_multiple_of(16) {
        encode_16(table, &data[len - 16..], &mut target[(len - 16) * 2..]);
    }
}

/// Encodes the 16 bytes at the start of the `data` into the 32 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn encode_16(table: uint8x16_t, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 16 bytes, which the index checks.
    let bytes: uint8x16_t = unsafe { vld1q_u8(data[..16].as_ptr()) };
    let high: uint8x16_t = vqtbl1q_u8(table, vshrq_n_u8::<4>(bytes));
    let low: uint8x16_t = vqtbl1q_u8(table, vandq_u8(bytes, vdupq_n_u8(0x0F)));
    let target: *mut u8 = target[..32].as_mut_ptr().cast::<u8>();
    // SAFETY: The slice is 32 bytes, which the index checks.
    // The store interleaves the 16 high and 16 low chars.
    unsafe { vst2q_u8(target, uint8x16x2_t(high, low)) };
}

/// Encodes the 8 bytes at the start of the `data` into the 16 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn encode_8(table: uint8x16_t, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 8 bytes, which the index checks.
    let bytes: uint8x8_t = unsafe { vld1_u8(data[..8].as_ptr()) };
    let (high, low): (uint8x8_t, uint8x8_t) = encode_nibbles(table, bytes);
    let target: *mut u8 = target[..16].as_mut_ptr().cast::<u8>();
    // SAFETY: The slice is 16 bytes, which the index checks.
    // The store interleaves the 8 high and 8 low chars.
    unsafe { vst2_u8(target, uint8x8x2_t(high, low)) };
}

/// Encodes the 4 bytes at the start of the `data` into the 8 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn encode_4(table: uint8x16_t, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let mut word: [u8; 4] = [0; 4];
    word.copy_from_slice(&data[..4]);
    let bytes: uint8x8_t = vcreate_u8(u32::from_le_bytes(word) as u64);
    let (high, low): (uint8x8_t, uint8x8_t) = encode_nibbles(table, bytes);
    // SAFETY: The slice is 8 bytes, which the index checks.
    unsafe { vst1_u8(target[..8].as_mut_ptr().cast::<u8>(), vzip1_u8(high, low)) };
}

/// Encodes the high and the low nibbles of the 8 `bytes` as hex chars with the `table`.
#[inline]
#[target_feature(enable = "neon")]
fn encode_nibbles(table: uint8x16_t, bytes: uint8x8_t) -> (uint8x8_t, uint8x8_t) {
    let high: uint8x8_t = vqtbl1_u8(table, vshr_n_u8::<4>(bytes));
    (high, vqtbl1_u8(table, vand_u8(bytes, vdup_n_u8(0x0F))))
}

/// Decodes the `data` into the `target`.
///
/// Returns the number of `data` bytes decoded.
/// It is all of them, or none if there are fewer than 8.
///
/// # Note
/// - The `data` length must be even.
/// - The `target` must hold at least half of it.
/// - Each char is decoded like `Hex::decode_byte` decodes it.
/// - So invalid data decodes the same as the scalar decoding.
/// - The full 32-char blocks are decoded, and then the last 32 chars, which overlap them.
/// - Shorter data is decoded as 2 overlapping blocks of 16 or 8 chars.
/// - So the scalar code decodes at most 6 chars.
#[inline]
pub(crate) fn decode_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { decode_blocks_neon(data, target) }
}

/// The `decode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(data.len().is_multiple_of(2) && target.len() * 2 >= data.len());

    let len: usize = data.len();
    match len {
        32.. => decode_full_blocks(data, target),
        16.. => {
            decode_16(data, target);
            if len > 16 {
                decode_16(&data[len - 16..], &mut target[(len - 16) / 2..]);
            }
        }
        8.. => {
            decode_8(data, target);
            if len > 8 {
                decode_8(&data[len - 8..], &mut target[(len - 8) / 2..]);
            }
        }
        _ => return 0,
    }
    len
}

/// Decodes the full 32-char blocks of the `data` into the `target`, and then the last 32 chars.
#[inline]
#[target_feature(enable = "neon")]
fn decode_full_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    let targets: &mut [[MaybeUninit<u8>; 16]] = target.as_chunks_mut::<16>().0;
    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        decode_32(block, target);
    }
    let len: usize = data.len();
    if !len.is_multiple_of(32) {
        decode_32(&data[len - 32..], &mut target[(len - 32) / 2..]);
    }
}

/// Decodes the 32 chars at the start of the `data` into the 16 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_32(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 32 bytes, which the index checks.
    // The load splits it into the 16 high and 16 low chars.
    let chars: uint8x16x2_t = unsafe { vld2q_u8(data[..32].as_ptr()) };
    let (mask, nine): (uint8x16_t, uint8x16_t) = (vdupq_n_u8(0x0F), vdupq_n_u8(9));
    let high: uint8x16_t = vmlaq_u8(vandq_u8(chars.0, mask), vshrq_n_u8::<6>(chars.0), nine);
    let low: uint8x16_t = vmlaq_u8(vandq_u8(chars.1, mask), vshrq_n_u8::<6>(chars.1), nine);
    let bytes: uint8x16_t = vorrq_u8(vshlq_n_u8::<4>(high), low);
    // SAFETY: The slice is 16 bytes, which the index checks.
    unsafe { vst1q_u8(target[..16].as_mut_ptr().cast::<u8>(), bytes) };
}

/// Decodes the 16 chars at the start of the `data` into the 8 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_16(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 16 bytes, which the index checks.
    // The load splits it into the 8 high and 8 low chars.
    let chars: uint8x8x2_t = unsafe { vld2_u8(data[..16].as_ptr()) };
    let bytes: uint8x8_t = decode_nibbles(chars.0, chars.1);
    // SAFETY: The slice is 8 bytes, which the index checks.
    unsafe { vst1_u8(target[..8].as_mut_ptr().cast::<u8>(), bytes) };
}

/// Decodes the 8 chars at the start of the `data` into the 4 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_8(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 8 bytes, which the index checks.
    let chars: uint8x8_t = unsafe { vld1_u8(data[..8].as_ptr()) };
    let bytes: uint8x8_t = decode_nibbles(vuzp1_u8(chars, chars), vuzp2_u8(chars, chars));
    let bytes: [u8; 4] = vget_lane_u32::<0>(vreinterpret_u32_u8(bytes)).to_le_bytes();
    for (target, b) in target[..4].iter_mut().zip(bytes) {
        target.write(b);
    }
}

/// Decodes the `high` and the `low` hex chars of 8 bytes.
#[inline]
#[target_feature(enable = "neon")]
fn decode_nibbles(high: uint8x8_t, low: uint8x8_t) -> uint8x8_t {
    let (mask, nine): (uint8x8_t, uint8x8_t) = (vdup_n_u8(0x0F), vdup_n_u8(9));
    let high: uint8x8_t = vmla_u8(vand_u8(high, mask), vshr_n_u8::<6>(high), nine);
    let low: uint8x8_t = vmla_u8(vand_u8(low, mask), vshr_n_u8::<6>(low), nine);
    vorr_u8(vshl_n_u8::<4>(high), low)
}
