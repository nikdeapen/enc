use crate::base_85::simd::shuffles::{
    CHAR_SHUFFLES, DIGIT_SHUFFLES, FIRST_SHUFFLES, QUAD_CHAR_SHUFFLES, QUAD_DIGIT_SHUFFLE,
    QUAD_FIRST_SHUFFLE, WIDEN_SHUFFLES,
};
use core::arch::aarch64::{
    uint8x16_t, uint8x16x2_t, uint8x16x3_t, uint8x16x4_t, uint16x8_t, uint32x4_t, uint64x2_t,
    vaddw_high_u16, vceqzq_u32, vcgeq_u32, vcgtq_u8, vcltq_u32, vdup_n_u8, vdupq_n_u8, vdupq_n_u32,
    vextq_u8, vget_high_u8, vget_low_u8, vget_low_u16, vget_low_u32, vgetq_lane_u32, vld1q_u8,
    vld1q_u8_x4, vmaxvq_u8, vmaxvq_u32, vminq_u8, vmlal_u8, vmlaq_n_u32, vmlsq_n_u16, vmlsq_n_u32,
    vmovl_u8, vmull_high_n_u32, vmull_n_u16, vmull_n_u32, vorrq_u8, vorrq_u32, vqdmulhq_n_s16,
    vqdmulhq_n_s32, vqtbl1q_u8, vqtbl2q_u8, vqtbl3q_u8, vqtbl4q_u8, vqtbx1q_u8, vqtbx2q_u8,
    vqtbx4q_u8, vreinterpretq_s16_u16, vreinterpretq_s32_u32, vreinterpretq_u8_u16,
    vreinterpretq_u8_u32, vreinterpretq_u16_s16, vreinterpretq_u16_u32, vreinterpretq_u32_s32,
    vreinterpretq_u32_u8, vreinterpretq_u32_u64, vrev32q_u8, vshrq_n_u16, vshrq_n_u32, vst1q_u8,
    vsubq_u8, vuzp1q_u8, vuzp1q_u16, vuzp2q_u32,
};
use core::mem::MaybeUninit;

/// The data length [encode_blocks] and [encode_nonzero_blocks] need to encode any of it.
///
/// # Note
/// - The scalar encoder is as fast for less data. The kernel has a fixed cost.
pub(crate) const MIN_BLOCKS_LEN: usize = 32;

/// The data length the decoders and validators of groups need to decode or check any of it.
///
/// # Note
/// - The scalar decoders and validators are as fast for less data. The kernels have a fixed cost.
pub(crate) const MIN_GROUPS_LEN: usize = 40;

/// The 85 chars of a variant in registers.
///
/// # Note
/// - The first 64 fill 4 registers. The last 21 are at the start of 2 more.
#[must_use]
#[derive(Copy, Clone)]
struct Chars {
    low: uint8x16x4_t,
    high: uint8x16x2_t,
}

/// The values of the chars below 128 in registers, in 2 halves of 64.
#[must_use]
#[derive(Copy, Clone)]
struct Values {
    low: uint8x16x4_t,
    high: uint8x16x4_t,
}

/// The digits of 4 groups.
///
/// # Note
/// - The `digits` are the 2nd, 4th, 3rd and 5th digits of the groups.
/// - The `first` are their 1st digits in 32-bit lanes.
#[must_use]
#[derive(Copy, Clone)]
struct Quad {
    digits: uint8x16_t,
    first: uint32x4_t,
}

/// Encodes the start of the data and gets how many bytes it encoded.
///
/// # Note
/// - It encodes a multiple of 16 bytes.
/// - The `target` has room for 5 chars per block.
#[inline]
pub(crate) fn encode_blocks(
    chars: &[u8; 85],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_BLOCKS_LEN {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { encode_blocks_neon::<false>(chars, data, target) }
}

/// Encodes the start of the data up to a block of zeros and gets how many bytes it encoded.
///
/// # Note
/// - It encodes a multiple of 16 bytes as 5 chars per block.
/// - It stops at the first 4 blocks with a block of zeros.
/// - Ascii85 encodes a block of zeros as `z`. So its blocks are encoded here up to one.
/// - The blocks are only encoded while the `target` has room for them.
#[inline]
pub(crate) fn encode_nonzero_blocks(
    chars: &[u8; 85],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_BLOCKS_LEN {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { encode_blocks_neon::<true>(chars, data, target) }
}

/// The NEON implementation of [encode_blocks] and [encode_nonzero_blocks].
///
/// # Note
/// - It stops at a block of zeros if `NONZERO`.
#[inline(never)]
#[target_feature(enable = "neon")]
fn encode_blocks_neon<const NONZERO: bool>(
    chars: &[u8; 85],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let chars: Chars = load_chars(chars);
    let mut encoded: usize = 0;
    for (block, target) in data
        .as_chunks::<64>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<80>().0)
    {
        // SAFETY: The `block` is 64 bytes.
        let bytes: uint8x16x4_t = unsafe { vld1q_u8_x4(block.as_ptr()) };
        if NONZERO {
            let uint8x16x4_t(a, b, c, d): uint8x16x4_t = bytes;
            let zeros: uint32x4_t = vorrq_u32(
                vorrq_u32(zero_blocks(a), zero_blocks(b)),
                vorrq_u32(zero_blocks(c), zero_blocks(d)),
            );
            if vmaxvq_u32(zeros) != 0 {
                break;
            }
        }
        encode_16(chars, bytes, target);
        encoded += 64;
    }
    for (quad, target) in data[encoded..]
        .as_chunks::<16>()
        .0
        .iter()
        .zip(target[encoded / 4 * 5..].as_chunks_mut::<20>().0)
    {
        // SAFETY: The `quad` is 16 bytes.
        let bytes: uint8x16_t = unsafe { vld1q_u8(quad.as_ptr()) };
        if NONZERO && vmaxvq_u32(zero_blocks(bytes)) != 0 {
            return encoded;
        }
        encode_4(chars, bytes, target);
        encoded += 16;
    }
    encoded
}

/// Gets a mask of the 4 blocks that are zero.
#[inline]
#[target_feature(enable = "neon")]
fn zero_blocks(bytes: uint8x16_t) -> uint32x4_t {
    vceqzq_u32(vreinterpretq_u32_u8(bytes))
}

/// Loads the 85 chars into registers.
#[inline]
#[target_feature(enable = "neon")]
fn load_chars(chars: &[u8; 85]) -> Chars {
    // SAFETY: The 3 loads are 64 bytes at 0 and 16 bytes at 64 and 69. They are in the 85 bytes.
    let (low, middle, end): (uint8x16x4_t, uint8x16_t, uint8x16_t) = unsafe {
        (
            vld1q_u8_x4(chars.as_ptr()),
            vld1q_u8(chars[64..].as_ptr()),
            vld1q_u8(chars[69..].as_ptr()),
        )
    };
    // The load at 69 has the last 5 chars at 11.
    let last: uint8x16_t = vextq_u8::<11>(end, end);
    Chars {
        low,
        high: uint8x16x2_t(middle, last),
    }
}

/// Maps digits to their chars.
///
/// # Note
/// - The `digits` must be less than 85.
#[inline]
#[target_feature(enable = "neon")]
fn to_chars(chars: Chars, digits: uint8x16_t) -> uint8x16_t {
    // A digit below 64 is out of the range of the high chars after the subtraction wraps.
    // So it keeps its low char.
    let low: uint8x16_t = vqtbl4q_u8(chars.low, digits);
    vqtbx2q_u8(low, chars.high, vsubq_u8(digits, vdupq_n_u8(64)))
}

/// Splits 4 big-endian blocks into their digits.
#[inline]
#[target_feature(enable = "neon")]
fn block_digits(bytes: uint8x16_t) -> Quad {
    let value: uint32x4_t = vreinterpretq_u32_u8(vrev32q_u8(bytes));

    // The value splits into its top 3 digits and its bottom 2 at `85^2`.
    // This is an exact multiply by `2^44 / 85^2`.
    let low: uint64x2_t = vmull_n_u32(vget_low_u32(value), 2_434_904_643);
    let high: uint64x2_t = vmull_high_n_u32(value, 2_434_904_643);
    let top: uint32x4_t = vshrq_n_u32::<12>(vuzp2q_u32(
        vreinterpretq_u32_u64(low),
        vreinterpretq_u32_u64(high),
    ));
    let bottom: uint32x4_t = vmlsq_n_u32(value, top, 7225);

    // The first digit of the top is a doubling multiply by `2^31 / 85^2`.
    // That is exact below 693,599. The top is at most `u32::MAX / 85^2`. That is 594,459.
    let first: uint32x4_t =
        vreinterpretq_u32_s32(vqdmulhq_n_s32(vreinterpretq_s32_u32(top), 297_230));
    let middle: uint32x4_t = vmlsq_n_u32(top, first, 7225);

    // The middle and the bottom are less than `85^2`. So each splits into 2 digits in 16 bits.
    let pairs: uint16x8_t =
        vuzp1q_u16(vreinterpretq_u16_u32(middle), vreinterpretq_u16_u32(bottom));
    let high_digits: uint16x8_t = vshrq_n_u16::<5>(vreinterpretq_u16_s16(vqdmulhq_n_s16(
        vreinterpretq_s16_u16(pairs),
        12_337,
    )));
    let low_digits: uint16x8_t = vmlsq_n_u16(pairs, high_digits, 85);
    Quad {
        digits: vuzp1q_u8(
            vreinterpretq_u8_u16(high_digits),
            vreinterpretq_u8_u16(low_digits),
        ),
        first,
    }
}

/// Packs the 1st digits of 4 quads into 16 bytes, in block order.
#[inline]
#[target_feature(enable = "neon")]
fn pack_first(a: uint32x4_t, b: uint32x4_t, c: uint32x4_t, d: uint32x4_t) -> uint8x16_t {
    let ab: uint16x8_t = vuzp1q_u16(vreinterpretq_u16_u32(a), vreinterpretq_u16_u32(b));
    let cd: uint16x8_t = vuzp1q_u16(vreinterpretq_u16_u32(c), vreinterpretq_u16_u32(d));
    vuzp1q_u8(vreinterpretq_u8_u16(ab), vreinterpretq_u8_u16(cd))
}

/// Encodes 16 blocks.
#[inline]
#[target_feature(enable = "neon")]
fn encode_16(chars: Chars, bytes: uint8x16x4_t, target: &mut [MaybeUninit<u8>; 80]) {
    let uint8x16x4_t(a, b, c, d): uint8x16x4_t = bytes;
    let (a, b, c, d): (Quad, Quad, Quad, Quad) = (
        block_digits(a),
        block_digits(b),
        block_digits(c),
        block_digits(d),
    );
    let first: uint8x16_t = to_chars(chars, pack_first(a.first, b.first, c.first, d.first));
    let (a, b, c, d): (uint8x16_t, uint8x16_t, uint8x16_t, uint8x16_t) = (
        to_chars(chars, a.digits),
        to_chars(chars, b.digits),
        to_chars(chars, c.digits),
        to_chars(chars, d.digits),
    );
    // SAFETY: The `CHAR_SHUFFLES` are 5 times 16 bytes.
    let shuffles: [uint8x16_t; 5] =
        CHAR_SHUFFLES.map(|s: [u8; 16]| unsafe { vld1q_u8(s.as_ptr()) });
    let encoded: [uint8x16_t; 5] = [
        vqtbl2q_u8(uint8x16x2_t(a, first), shuffles[0]),
        vqtbl3q_u8(uint8x16x3_t(a, b, first), shuffles[1]),
        vqtbl3q_u8(uint8x16x3_t(b, c, first), shuffles[2]),
        vqtbl3q_u8(uint8x16x3_t(c, d, first), shuffles[3]),
        vqtbl2q_u8(uint8x16x2_t(d, first), shuffles[4]),
    ];
    for (encoded, target) in encoded.iter().zip(target.as_chunks_mut::<16>().0) {
        // SAFETY: The `target` is 16 bytes.
        unsafe { vst1q_u8(target.as_mut_ptr().cast::<u8>(), *encoded) };
    }
}

/// Encodes 4 blocks.
#[inline]
#[target_feature(enable = "neon")]
fn encode_4(chars: Chars, bytes: uint8x16_t, target: &mut [MaybeUninit<u8>; 20]) {
    let digits: Quad = block_digits(bytes);
    let zero: uint32x4_t = vdupq_n_u32(0);
    let first: uint8x16_t = to_chars(chars, pack_first(digits.first, zero, zero, zero));
    let table: uint8x16x2_t = uint8x16x2_t(to_chars(chars, digits.digits), first);
    // SAFETY: The `QUAD_CHAR_SHUFFLES` are 2 times 16 bytes.
    let shuffles: [uint8x16_t; 2] =
        QUAD_CHAR_SHUFFLES.map(|s: [u8; 16]| unsafe { vld1q_u8(s.as_ptr()) });
    // SAFETY: The `target` is 20 bytes.
    unsafe {
        vst1q_u8(
            target.as_mut_ptr().cast::<u8>(),
            vqtbl2q_u8(table, shuffles[0]),
        )
    };
    let last: u32 = vgetq_lane_u32::<0>(vreinterpretq_u32_u8(vqtbl2q_u8(table, shuffles[1])));
    for (target, c) in target[16..].iter_mut().zip(last.to_le_bytes()) {
        target.write(c);
    }
}

/// Decodes the start of the data and gets how many chars it decoded.
///
/// # Note
/// - It decodes a multiple of 20 chars.
/// - The `target` has room for 4 bytes per group.
/// - Invalid data decodes the same as with the scalar decoding. A group above `u32::MAX` wraps.
#[inline]
pub(crate) fn decode_groups(
    values: &[u8; 256],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_GROUPS_LEN {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { decode_groups_neon::<false>(values, data, target) }
}

/// Decodes the start of an Ascii85 body and gets how many chars it decoded.
///
/// # Note
/// - It decodes a multiple of 20 chars.
/// - It stops at the first 4 groups with a char that isn't a digit.
/// - The `values` are the Ascii85 values. They are the chars minus `!`.
/// - The groups are only decoded while the `target` has room for them.
/// - A group above `u32::MAX` wraps.
#[inline]
pub(crate) fn decode_digit_groups(
    values: &[u8; 256],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_GROUPS_LEN {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { decode_groups_neon::<true>(values, data, target) }
}

/// The NEON implementation of [decode_groups] and [decode_digit_groups].
///
/// # Note
/// - With `DIGITS`, it decodes Ascii85 and stops at a char that isn't a digit.
#[inline(never)]
#[target_feature(enable = "neon")]
fn decode_groups_neon<const DIGITS: bool>(
    values: &[u8; 256],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let values: Values = if DIGITS {
        empty_values()
    } else {
        load_values(values)
    };
    let mut decoded: usize = 0;
    for (block, target) in data
        .as_chunks::<80>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<64>().0)
    {
        let (quads, digits): ([Quad; 4], uint8x16_t) = group_digits_16::<DIGITS>(values, block);
        if DIGITS && has_top_bit(digits) {
            break;
        }
        for (quad, target) in quads.iter().zip(target.as_chunks_mut::<16>().0) {
            store_quad(*quad, target);
        }
        decoded += 80;
    }
    for (quad, target) in data[decoded..]
        .as_chunks::<20>()
        .0
        .iter()
        .zip(target[decoded / 5 * 4..].as_chunks_mut::<16>().0)
    {
        let (quad, digits): (Quad, uint8x16_t) = group_digits_4::<DIGITS>(values, quad);
        if DIGITS && has_top_bit(digits) {
            return decoded;
        }
        store_quad(quad, target);
        decoded += 20;
    }
    decoded
}

/// Stores the 4 groups of a quad as big-endian blocks.
#[inline]
#[target_feature(enable = "neon")]
fn store_quad(quad: Quad, target: &mut [MaybeUninit<u8>; 16]) {
    let bytes: uint8x16_t = vrev32q_u8(vreinterpretq_u8_u32(quad_value(quad).0));
    // SAFETY: The `target` is 16 bytes.
    unsafe { vst1q_u8(target.as_mut_ptr().cast::<u8>(), bytes) };
}

/// Checks the start of the data and gets how many chars it checked.
///
/// # Note
/// - It checks a multiple of 20 chars.
/// - It's `None` if a group has an invalid char or doesn't fit in 4 bytes.
#[inline]
pub(crate) fn valid_groups(values: &[u8; 256], data: &[u8]) -> Option<usize> {
    if data.len() < MIN_GROUPS_LEN {
        return Some(0);
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { valid_groups_neon::<false, false>(values, data) }
}

/// Checks the start of an Ascii85 body and gets how many chars it checked.
///
/// # Note
/// - It checks a multiple of 20 chars.
/// - It stops at the first 4 groups with a char that isn't a digit.
/// - It's `None` if a group before them doesn't fit in 4 bytes.
/// - The `values` are the Ascii85 values. They are the chars minus `!`.
/// - With `CANONICAL`, a zero group is invalid.
#[inline]
pub(crate) fn valid_digit_groups<const CANONICAL: bool>(
    values: &[u8; 256],
    data: &[u8],
) -> Option<usize> {
    if data.len() < MIN_GROUPS_LEN {
        return Some(0);
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { valid_groups_neon::<true, CANONICAL>(values, data) }
}

/// The NEON implementation of [valid_groups] and [valid_digit_groups].
///
/// # Note
/// - With `DIGITS`, it checks Ascii85 and stops at a char that isn't a digit.
/// - With `CANONICAL`, a zero group is invalid.
#[inline(never)]
#[target_feature(enable = "neon")]
fn valid_groups_neon<const DIGITS: bool, const CANONICAL: bool>(
    values: &[u8; 256],
    data: &[u8],
) -> Option<usize> {
    let values: Values = if DIGITS {
        empty_values()
    } else {
        load_values(values)
    };
    let mut checked: usize = 0;
    if DIGITS {
        for block in data.as_chunks::<80>().0 {
            let (quads, block_digits): ([Quad; 4], uint8x16_t) =
                group_digits_16::<true>(values, block);
            if has_top_bit(block_digits) {
                break;
            }
            let block_invalid: uint32x4_t = quads
                .iter()
                .fold(vdupq_n_u32(0), |all: uint32x4_t, quad: &Quad| {
                    vorrq_u32(all, quad_invalid::<CANONICAL>(*quad))
                });
            if vmaxvq_u32(block_invalid) != 0 {
                return None;
            }
            checked += 80;
        }
        for quad in data[checked..].as_chunks::<20>().0 {
            let (quad, quad_digits): (Quad, uint8x16_t) = group_digits_4::<true>(values, quad);
            if has_top_bit(quad_digits) {
                return Some(checked);
            }
            if vmaxvq_u32(quad_invalid::<CANONICAL>(quad)) != 0 {
                return None;
            }
            checked += 20;
        }
        return Some(checked);
    }
    // The value of a char that isn't in the alphabet has the top bit.
    let mut digits: uint8x16_t = vdupq_n_u8(0);
    let mut invalid: uint32x4_t = vdupq_n_u32(0);
    for chunk in data.as_chunks::<80>().0.chunks(16) {
        for block in chunk {
            let (quads, block_digits): ([Quad; 4], uint8x16_t) =
                group_digits_16::<false>(values, block);
            let block_invalid: uint32x4_t = quads
                .iter()
                .fold(vdupq_n_u32(0), |all: uint32x4_t, quad: &Quad| {
                    vorrq_u32(all, quad_invalid::<CANONICAL>(*quad))
                });
            digits = vorrq_u8(digits, block_digits);
            invalid = vorrq_u32(invalid, block_invalid);
        }
        if has_top_bit(digits) || vmaxvq_u32(invalid) != 0 {
            return None;
        }
        checked += chunk.len() * 80;
    }
    for quad in data[checked..].as_chunks::<20>().0 {
        let (quad, quad_digits): (Quad, uint8x16_t) = group_digits_4::<false>(values, quad);
        let quad_invalid: uint32x4_t = quad_invalid::<CANONICAL>(quad);
        digits = vorrq_u8(digits, quad_digits);
        invalid = vorrq_u32(invalid, quad_invalid);
        checked += 20;
    }
    (!has_top_bit(digits) && vmaxvq_u32(invalid) == 0).then_some(checked)
}

/// Creates the zeroed [Values] for Ascii85.
///
/// # Note
/// - The digits of Ascii85 are computed without them.
#[inline]
#[target_feature(enable = "neon")]
fn empty_values() -> Values {
    let zero: uint8x16_t = vdupq_n_u8(0);
    let zeros: uint8x16x4_t = uint8x16x4_t(zero, zero, zero, zero);
    Values {
        low: zeros,
        high: zeros,
    }
}

/// Checks if any byte has the top bit.
#[inline]
#[target_feature(enable = "neon")]
fn has_top_bit(bytes: uint8x16_t) -> bool {
    vmaxvq_u8(bytes) >= 0x80
}

/// Loads the values of the chars below 128 into registers.
#[inline]
#[target_feature(enable = "neon")]
fn load_values(values: &[u8; 256]) -> Values {
    // SAFETY: The 2 loads are 64 bytes at 0 and 64. They are in the 256 bytes.
    unsafe {
        Values {
            low: vld1q_u8_x4(values.as_ptr()),
            high: vld1q_u8_x4(values[64..].as_ptr()),
        }
    }
}

/// Maps chars to their values like the scalar decoding.
///
/// # Note
/// - With `DIGITS`, it maps them to their Ascii85 digits instead.
/// - An Ascii85 char that isn't a digit maps to `0xFF`. That has the top bit.
#[inline]
#[target_feature(enable = "neon")]
fn to_digits<const DIGITS: bool>(values: Values, chars: uint8x16_t) -> uint8x16_t {
    if DIGITS {
        let digits: uint8x16_t = vsubq_u8(chars, vdupq_n_u8(b'!'));
        return vorrq_u8(digits, vcgtq_u8(digits, vdupq_n_u8(84)));
    }
    // A char above 127 maps as 127. That is in no alphabet.
    // So it's `INVALID` like in the 256 values.
    let chars: uint8x16_t = vminq_u8(chars, vdupq_n_u8(127));
    // A char below 64 is out of the range of the high values after the subtraction wraps.
    let low: uint8x16_t = vqtbl4q_u8(values.low, chars);
    vqtbx4q_u8(low, values.high, vsubq_u8(chars, vdupq_n_u8(64)))
}

/// Splits 16 groups into the digits of 4 quads and gets all the digits ORed together.
///
/// # Note
/// - The ORed digits have the top bit if a char is invalid.
#[inline]
#[target_feature(enable = "neon")]
fn group_digits_16<const DIGITS: bool>(
    values: Values,
    block: &[u8; 80],
) -> ([Quad; 4], uint8x16_t) {
    // SAFETY: The `block` is 80 bytes.
    let (uint8x16x4_t(a, b, c, d), e): (uint8x16x4_t, uint8x16_t) =
        unsafe { (vld1q_u8_x4(block.as_ptr()), vld1q_u8(block[64..].as_ptr())) };
    let (a, b, c, d, e): (uint8x16_t, uint8x16_t, uint8x16_t, uint8x16_t, uint8x16_t) = (
        to_digits::<DIGITS>(values, a),
        to_digits::<DIGITS>(values, b),
        to_digits::<DIGITS>(values, c),
        to_digits::<DIGITS>(values, d),
        to_digits::<DIGITS>(values, e),
    );
    let digits: uint8x16_t = vorrq_u8(vorrq_u8(vorrq_u8(a, b), vorrq_u8(c, d)), e);

    // SAFETY: Each shuffle table holds 16-byte arrays.
    let shuffles: [uint8x16_t; 4] =
        DIGIT_SHUFFLES.map(|s: [u8; 16]| unsafe { vld1q_u8(s.as_ptr()) });
    let first_shuffles: [uint8x16_t; 2] =
        FIRST_SHUFFLES.map(|s: [u8; 16]| unsafe { vld1q_u8(s.as_ptr()) });
    let widen: [uint8x16_t; 4] = WIDEN_SHUFFLES.map(|s: [u8; 16]| unsafe { vld1q_u8(s.as_ptr()) });
    let first: uint8x16_t = vqtbx1q_u8(
        vqtbl4q_u8(uint8x16x4_t(a, b, c, d), first_shuffles[0]),
        e,
        first_shuffles[1],
    );
    let quads: [Quad; 4] = [
        (vqtbl2q_u8(uint8x16x2_t(a, b), shuffles[0]), widen[0]),
        (vqtbl2q_u8(uint8x16x2_t(b, c), shuffles[1]), widen[1]),
        (vqtbl2q_u8(uint8x16x2_t(c, d), shuffles[2]), widen[2]),
        (vqtbl2q_u8(uint8x16x2_t(d, e), shuffles[3]), widen[3]),
    ]
    .map(|(digits, widen): (uint8x16_t, uint8x16_t)| Quad {
        digits,
        first: vreinterpretq_u32_u8(vqtbl1q_u8(first, widen)),
    });
    (quads, digits)
}

/// Splits 4 groups into the digits of a quad and gets all the digits ORed together.
///
/// # Note
/// - The ORed digits have the top bit if a char is invalid.
#[inline]
#[target_feature(enable = "neon")]
fn group_digits_4<const DIGITS: bool>(values: Values, quad: &[u8; 20]) -> (Quad, uint8x16_t) {
    // SAFETY: The 2 loads overlap within the 20-byte `quad`.
    let (a, b): (uint8x16_t, uint8x16_t) =
        unsafe { (vld1q_u8(quad.as_ptr()), vld1q_u8(quad[4..].as_ptr())) };
    // SAFETY: The shuffle tables are 16 bytes.
    let (digit_shuffle, first_shuffle): (uint8x16_t, uint8x16_t) = unsafe {
        (
            vld1q_u8(QUAD_DIGIT_SHUFFLE.as_ptr()),
            vld1q_u8(QUAD_FIRST_SHUFFLE.as_ptr()),
        )
    };
    let (a, b): (uint8x16_t, uint8x16_t) = (
        to_digits::<DIGITS>(values, a),
        to_digits::<DIGITS>(values, b),
    );
    let quad: Quad = Quad {
        digits: vqtbl2q_u8(uint8x16x2_t(a, b), digit_shuffle),
        first: vreinterpretq_u32_u8(vqtbl1q_u8(a, first_shuffle)),
    };
    (quad, vorrq_u8(a, b))
}

/// Gets the values of the 4 groups of a quad and the values of their last 4 digits.
///
/// # Note
/// - The values of the groups wrap above `u32::MAX`.
#[inline]
#[target_feature(enable = "neon")]
fn quad_value(quad: Quad) -> (uint32x4_t, uint32x4_t) {
    // The 2nd and 4th digits are the high digits of 2 pairs.
    // The 3rd and 5th are the low digits.
    let pairs: uint16x8_t = vmlal_u8(
        vmovl_u8(vget_high_u8(quad.digits)),
        vget_low_u8(quad.digits),
        vdup_n_u8(85),
    );
    let rest: uint32x4_t = vaddw_high_u16(vmull_n_u16(vget_low_u16(pairs), 7225), pairs);
    (vmlaq_n_u32(rest, quad.first, 52_200_625), rest)
}

/// Gets a mask of the groups of a quad whose values don't fit in 4 bytes.
///
/// # Note
/// - With `CANONICAL`, the groups that are zero are also in it.
#[inline]
#[target_feature(enable = "neon")]
fn quad_invalid<const CANONICAL: bool>(quad: Quad) -> uint32x4_t {
    let (value, rest): (uint32x4_t, uint32x4_t) = quad_value(quad);
    // A 1st digit above 82 times `85^4` is too big.
    // Below it, the value only wraps when it's too big.
    let too_big: uint32x4_t = vorrq_u32(
        vcgeq_u32(quad.first, vdupq_n_u32(83)),
        vcltq_u32(value, rest),
    );
    if CANONICAL {
        // Ascii85 encodes a block of zeros as `z`. So a zero group isn't canonical.
        vorrq_u32(too_big, vceqzq_u32(value))
    } else {
        too_big
    }
}
