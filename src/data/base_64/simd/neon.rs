use crate::base_64::Base64;
use crate::data::base_64::decode::SHIFTS;
use crate::data::base_64::encode::CHARS;
use crate::data::base_64::simd::{HIGH_NIBBLE_BITS, low_nibble_bits};
use core::arch::aarch64::{
    int16x8_t, uint8x16_t, uint8x16x3_t, uint8x16x4_t, uint16x8_t, uint32x4_t, vaddq_u8, vandq_u8,
    vandq_u16, vandq_u32, vbslq_u8, vceqq_u8, vdupq_n_s32, vdupq_n_u8, vdupq_n_u16, vdupq_n_u32,
    vget_low_u8, vgetq_lane_u32, vld1q_u8, vld1q_u8_x4, vld3q_u8, vld4q_u8, vminq_u8, vminvq_u8,
    vorrq_u8, vorrq_u16, vorrq_u32, vqtbl1q_u8, vqtbl4q_u8, vreinterpretq_s16_s32,
    vreinterpretq_u8_u16, vreinterpretq_u8_u32, vreinterpretq_u16_u8, vreinterpretq_u16_u32,
    vreinterpretq_u32_u8, vreinterpretq_u32_u16, vsetq_lane_u8, vshlq_n_u8, vshlq_n_u16,
    vshlq_n_u32, vshlq_u16, vshrq_n_u8, vshrq_n_u16, vshrq_n_u32, vst1_u8, vst1q_u8, vst3q_u8,
    vst4q_u8,
};
use core::mem::MaybeUninit;

/// The shuffle of each 12 bytes into a 32-bit lane per group, as the bytes `[b, a, c, b]` of the group `[a, b, c]`.
static GROUP_SHUFFLE: [u8; 16] = [1, 0, 2, 1, 4, 3, 5, 4, 7, 6, 8, 7, 10, 9, 11, 10];

/// The shuffle of the 3 decoded bytes from each 32-bit lane into the first 12 bytes.
static BYTE_SHUFFLE: [u8; 16] = [
    2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, 0xFF, 0xFF, 0xFF, 0xFF,
];

/// Encodes the `data` into the `target` with the `base_64` config, without padding.
///
/// Returns the number of `data` bytes encoded.
///
/// # Note
/// - The `target` length must be exactly the unpadded encoded length.
#[inline]
pub(crate) fn encode_blocks(
    base_64: &Base64,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { encode_blocks_neon(base_64, data, target) }
}

/// The `encode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn encode_blocks_neon(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() < 16 {
        return 0;
    }

    // SAFETY: The `CHARS` are 64 bytes.
    let uint8x16x4_t(a, b, c, d) = unsafe { vld1q_u8_x4(CHARS.as_ptr()) };
    let d: uint8x16_t = vsetq_lane_u8::<14>(base_64.v63(), d);
    let chars: uint8x16x4_t = uint8x16x4_t(a, b, c, vsetq_lane_u8::<15>(base_64.v64(), d));
    let blocks: &[[u8; 48]] = data.as_chunks::<48>().0;
    for (block, target) in blocks.iter().zip(target.as_chunks_mut::<64>().0) {
        *target = encode_block(chars, block);
    }
    encode_rest(chars, data, blocks.len() * 48, target)
}

/// Encodes the full groups of the `data` after the `encoded` bytes, 4 groups at a time.
///
/// Returns the number of `data` bytes encoded in all.
///
/// # Note
/// - The `data` must have at least 16 bytes, so the last 4 groups can be encoded again with the earlier groups.
#[inline]
#[target_feature(enable = "neon")]
fn encode_rest(
    chars: uint8x16x4_t,
    data: &[u8],
    encoded: usize,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let end: usize = data.len() / 3 * 3;
    let mut start: usize = encoded;
    while start + 12 <= end {
        encode_groups(chars, data, start, &mut target[start / 3 * 4..]);
        start += 12;
    }
    if start < end {
        // The last groups are encoded with the groups before them, which are encoded again as the same chars.
        encode_groups(chars, data, end - 12, &mut target[(end - 12) / 3 * 4..]);
    }
    end
}

/// Encodes the 4 groups at the `start` of the `data` into the first 16 bytes of the `target`.
///
/// # Note
/// - The `data` must have at least 16 bytes, since the groups are loaded as 16 bytes.
#[inline]
#[target_feature(enable = "neon")]
fn encode_groups(chars: uint8x16x4_t, data: &[u8], start: usize, target: &mut [MaybeUninit<u8>]) {
    // The load starts earlier near the end of the `data`, & the shuffle skips the extra bytes.
    let load: usize = start.min(data.len() - 16);
    let skip: uint8x16_t = vdupq_n_u8((start - load) as u8);
    // SAFETY: The load is 16 bytes from at most 16 bytes before the end of the `data`.
    let bytes: uint8x16_t = unsafe { vld1q_u8(data[load..].as_ptr()) };
    // SAFETY: The `GROUP_SHUFFLE` is 16 bytes.
    let shuffle: uint8x16_t = vaddq_u8(unsafe { vld1q_u8(GROUP_SHUFFLE.as_ptr()) }, skip);
    let lanes: uint16x8_t = vreinterpretq_u16_u8(vqtbl1q_u8(bytes, shuffle));

    // Each 16-bit lane pair `[ab, bc]` gets its 1st & 3rd indices shifted down & its 2nd & 4th shifted up.
    let high_mask: uint16x8_t = vreinterpretq_u16_u32(vdupq_n_u32(0x0FC0_FC00));
    let high_shifts: int16x8_t = vreinterpretq_s16_s32(vdupq_n_s32(0xFFFA_FFF6_u32 as i32));
    let low_mask: uint16x8_t = vreinterpretq_u16_u32(vdupq_n_u32(0x003F_03F0));
    let low_shifts: int16x8_t = vreinterpretq_s16_s32(vdupq_n_s32(0x0008_0004));
    let high: uint16x8_t = vshlq_u16(vandq_u16(lanes, high_mask), high_shifts);
    let low: uint16x8_t = vshlq_u16(vandq_u16(lanes, low_mask), low_shifts);
    let indices: uint8x16_t = vreinterpretq_u8_u16(vorrq_u16(high, low));

    // SAFETY: The `target` has at least 16 bytes, which the 4 groups are encoded as.
    unsafe {
        vst1q_u8(
            target[..16].as_mut_ptr().cast::<u8>(),
            vqtbl4q_u8(chars, indices),
        )
    };
}

/// Encodes the 16 groups of the `block` with the `chars`.
#[inline]
#[target_feature(enable = "neon")]
fn encode_block(chars: uint8x16x4_t, block: &[u8; 48]) -> [MaybeUninit<u8>; 64] {
    // SAFETY: The `block` is 48 bytes, and the load splits it into the 1st, 2nd & 3rd bytes of each group.
    let uint8x16x3_t(a, b, c) = unsafe { vld3q_u8(block.as_ptr()) };
    let mask: uint8x16_t = vdupq_n_u8(0x3F);
    let i0: uint8x16_t = vshrq_n_u8::<2>(a);
    let i1: uint8x16_t = vandq_u8(vorrq_u8(vshlq_n_u8::<4>(a), vshrq_n_u8::<4>(b)), mask);
    let i2: uint8x16_t = vandq_u8(vorrq_u8(vshlq_n_u8::<2>(b), vshrq_n_u8::<6>(c)), mask);
    let i3: uint8x16_t = vandq_u8(c, mask);
    let encoded: uint8x16x4_t = uint8x16x4_t(
        vqtbl4q_u8(chars, i0),
        vqtbl4q_u8(chars, i1),
        vqtbl4q_u8(chars, i2),
        vqtbl4q_u8(chars, i3),
    );
    let mut target: [MaybeUninit<u8>; 64] = [MaybeUninit::uninit(); 64];
    // SAFETY: The `target` is 64 bytes, and the store interleaves the 4 chars of each group.
    unsafe { vst4q_u8(target.as_mut_ptr().cast::<u8>(), encoded) };
    target
}

/// The constants to decode chars with a config.
#[derive(Copy, Clone)]
struct Decoding {
    shifts: uint8x16_t,
    v63: uint8x16_t,
    v64: uint8x16_t,
}

/// Decodes the unpadded `data` into the `target` with the `base_64` config.
///
/// Returns the number of `data` bytes decoded.
///
/// # Note
/// - The `target` length must be exactly the decoded length.
/// - Each char is decoded like `Base64::decode_char` decodes it, so invalid data decodes the same as the scalar decoding.
#[inline]
pub(crate) fn decode_blocks(
    base_64: &Base64,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { decode_blocks_neon(base_64, data, target) }
}

/// The `decode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() < 16 {
        return 0;
    }

    let decoding: Decoding = Decoding {
        // SAFETY: The `SHIFTS` are 16 bytes.
        shifts: unsafe { vld1q_u8(SHIFTS.as_ptr()) },
        v63: vdupq_n_u8(base_64.v63()),
        v64: vdupq_n_u8(base_64.v64()),
    };
    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    for (block, target) in blocks.iter().zip(target.as_chunks_mut::<48>().0) {
        *target = decode_block(decoding, block);
    }
    decode_rest(decoding, data, blocks.len() * 64, target)
}

/// Decodes the full groups of the `data` after the `decoded` chars, 4 groups at a time.
///
/// Returns the number of `data` bytes decoded in all.
///
/// # Note
/// - The `data` must have at least 16 bytes, so the last 4 groups can be decoded again with the earlier groups.
#[inline]
#[target_feature(enable = "neon")]
fn decode_rest(
    decoding: Decoding,
    data: &[u8],
    decoded: usize,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let end: usize = data.len() / 4 * 4;
    let mut start: usize = decoded;
    while start + 16 <= end {
        decode_groups(decoding, &data[start..], &mut target[start / 4 * 3..]);
        start += 16;
    }
    if start < end {
        // The last groups are decoded with the groups before them, which are decoded again as the same bytes.
        decode_groups(
            decoding,
            &data[end - 16..],
            &mut target[(end - 16) / 4 * 3..],
        );
    }
    end
}

/// Decodes the first 4 groups of the `chars` into the first 12 bytes of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_groups(decoding: Decoding, chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The `chars` have at least 16 bytes.
    let values: uint8x16_t = decode_chars(decoding, unsafe { vld1q_u8(chars[..16].as_ptr()) });
    let bytes: uint8x16_t = pack_values(values);
    let target: &mut [MaybeUninit<u8>] = &mut target[..12];
    // SAFETY: The `target` has 12 bytes: the 8-byte store & the unaligned 4-byte write after it.
    unsafe {
        vst1_u8(target.as_mut_ptr().cast::<u8>(), vget_low_u8(bytes));
        let last: u32 = vgetq_lane_u32::<2>(vreinterpretq_u32_u8(bytes));
        target
            .as_mut_ptr()
            .add(8)
            .cast::<u32>()
            .write_unaligned(last);
    }
}

/// Packs the 4 6-bit `values` of each 32-bit lane into 3 bytes, in the first 12 bytes.
#[inline]
#[target_feature(enable = "neon")]
fn pack_values(values: uint8x16_t) -> uint8x16_t {
    // Each 16-bit lane gets 2 values as 12 bits, then each 32-bit lane gets 4 values as 24 bits.
    let pairs: uint16x8_t = vreinterpretq_u16_u8(values);
    let pairs: uint16x8_t = vorrq_u16(
        vshlq_n_u16::<6>(vandq_u16(pairs, vdupq_n_u16(0xFF))),
        vshrq_n_u16::<8>(pairs),
    );
    let groups: uint32x4_t = vreinterpretq_u32_u16(pairs);
    let groups: uint32x4_t = vorrq_u32(
        vshlq_n_u32::<12>(vandq_u32(groups, vdupq_n_u32(0xFFFF))),
        vshrq_n_u32::<16>(groups),
    );
    // SAFETY: The `BYTE_SHUFFLE` is 16 bytes.
    let shuffle: uint8x16_t = unsafe { vld1q_u8(BYTE_SHUFFLE.as_ptr()) };
    vqtbl1q_u8(vreinterpretq_u8_u32(groups), shuffle)
}

/// Decodes the 16 groups of the `block`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_block(decoding: Decoding, block: &[u8; 64]) -> [MaybeUninit<u8>; 48] {
    // SAFETY: The `block` is 64 bytes, and the load splits it into the 1st, 2nd, 3rd & 4th chars of each group.
    let chars: uint8x16x4_t = unsafe { vld4q_u8(block.as_ptr()) };
    let a: uint8x16_t = decode_chars(decoding, chars.0);
    let b: uint8x16_t = decode_chars(decoding, chars.1);
    let c: uint8x16_t = decode_chars(decoding, chars.2);
    let d: uint8x16_t = decode_chars(decoding, chars.3);
    let decoded: uint8x16x3_t = uint8x16x3_t(
        vorrq_u8(vshlq_n_u8::<2>(a), vshrq_n_u8::<4>(b)),
        vorrq_u8(vshlq_n_u8::<4>(b), vshrq_n_u8::<2>(c)),
        vorrq_u8(vshlq_n_u8::<6>(c), d),
    );
    let mut target: [MaybeUninit<u8>; 48] = [MaybeUninit::uninit(); 48];
    // SAFETY: The `target` is 48 bytes, and the store interleaves the 3 bytes of each group.
    unsafe { vst3q_u8(target.as_mut_ptr().cast::<u8>(), decoded) };
    target
}

/// Decodes the 16 `chars` as 6-bit values.
#[inline]
#[target_feature(enable = "neon")]
fn decode_chars(decoding: Decoding, chars: uint8x16_t) -> uint8x16_t {
    let shifts: uint8x16_t = vqtbl1q_u8(decoding.shifts, vshrq_n_u8::<4>(chars));
    let values: uint8x16_t = vandq_u8(vaddq_u8(chars, shifts), vdupq_n_u8(0x3F));
    let values: uint8x16_t = vbslq_u8(vceqq_u8(chars, decoding.v63), vdupq_n_u8(62), values);
    vbslq_u8(vceqq_u8(chars, decoding.v64), vdupq_n_u8(63), values)
}

/// Checks if the full 64-byte blocks of the `data` are chars of the `base_64` config.
///
/// Returns the number of `data` bytes checked, or `None` if a block has an invalid char.
#[inline]
pub(crate) fn validate_blocks(base_64: &Base64, data: &[u8]) -> Option<usize> {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { validate_blocks_neon(base_64, data) }
}

/// The `validate_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn validate_blocks_neon(base_64: &Base64, data: &[u8]) -> Option<usize> {
    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    if blocks.is_empty() {
        return Some(0);
    }

    let low_bits: [u8; 16] = low_nibble_bits(base_64);
    // SAFETY: Both tables are 16 bytes.
    let (low_bits, high_bits): (uint8x16_t, uint8x16_t) = unsafe {
        (
            vld1q_u8(low_bits.as_ptr()),
            vld1q_u8(HIGH_NIBBLE_BITS.as_ptr()),
        )
    };
    for block in blocks {
        // SAFETY: The `block` is 64 bytes.
        let chars: uint8x16x4_t = unsafe { vld1q_u8_x4(block.as_ptr()) };
        let valid: uint8x16_t = vminq_u8(
            vminq_u8(
                char_bits(low_bits, high_bits, chars.0),
                char_bits(low_bits, high_bits, chars.1),
            ),
            vminq_u8(
                char_bits(low_bits, high_bits, chars.2),
                char_bits(low_bits, high_bits, chars.3),
            ),
        );
        if vminvq_u8(valid) == 0 {
            return None;
        }
    }
    Some(blocks.len() * 64)
}

/// Gets the bits of each of the 16 `chars`, which are `0` for an invalid char.
#[inline]
#[target_feature(enable = "neon")]
fn char_bits(low_bits: uint8x16_t, high_bits: uint8x16_t, chars: uint8x16_t) -> uint8x16_t {
    let low: uint8x16_t = vqtbl1q_u8(low_bits, vandq_u8(chars, vdupq_n_u8(0x0F)));
    let high: uint8x16_t = vqtbl1q_u8(high_bits, vshrq_n_u8::<4>(chars));
    vandq_u8(low, high)
}
