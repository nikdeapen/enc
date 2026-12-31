use crate::base_45::encode::CHARS;
use crate::base_45::simd::VALUES;
use core::arch::aarch64::{
    uint8x8_t, uint8x8x3_t, uint8x16_t, uint8x16x2_t, uint8x16x3_t, uint8x16x4_t, uint16x8_t,
    vceqzq_u8, vcgtq_u8, vcltq_u16, vcombine_u8, vdup_n_u8, vdupq_n_u8, vdupq_n_u16, vget_high_u8,
    vget_low_u8, vget_low_u16, vld1q_u8, vld1q_u8_x2, vld1q_u8_x3, vld1q_u8_x4, vld3_u8, vld3q_u8,
    vmaxq_u8, vmaxvq_u8, vminq_u8, vmlal_u8, vmlaq_n_u16, vmlsq_n_u16, vmovl_u8, vmovn_u16,
    vmull_high_n_u16, vmull_n_u16, vorrq_u8, vorrq_u16, vqdmulhq_n_s16, vqsubq_u8, vqtbl3_u8,
    vqtbl3q_u8, vqtbl4q_u8, vreinterpretq_s16_u16, vreinterpretq_u8_u16, vreinterpretq_u16_s16,
    vreinterpretq_u16_u8, vreinterpretq_u16_u32, vrev16q_u8, vshrq_n_s16, vshrq_n_u16, vst1q_u8,
    vst1q_u8_x2, vst3_u8, vst3q_u8, vsubq_u8, vuzp2q_u16,
};
use core::mem::MaybeUninit;

/// The length of the data that [encode_pairs] needs to encode any of it.
pub(crate) const MIN_PAIRS_LEN: usize = 16;

/// The length of the data that [decode_groups] needs to decode any of it.
pub(crate) const MIN_GROUPS_LEN: usize = 24;

/// The length of the data that [valid_groups] needs to check any of it.
///
/// # Note
/// - The scalar validator is faster for fewer chars. It has no reductions.
pub(crate) const MIN_VALID_LEN: usize = 48;

/// The 45 chars, padded to a table of 3 registers.
static TABLE: [u8; 48] = table();

/// Encodes the start of the data and gets how many bytes it encoded.
///
/// # Note
/// - It encodes full blocks of 8 pairs. So the number of bytes is a multiple of 16.
/// - The `target` has room for 3 chars per pair.
#[inline]
pub(crate) fn encode_pairs(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() < MIN_PAIRS_LEN {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { encode_pairs_neon(data, target) }
}

/// The NEON implementation of [encode_pairs].
#[inline(never)]
#[target_feature(enable = "neon")]
fn encode_pairs_neon(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: The `TABLE` is 48 bytes.
    let chars: uint8x16x3_t = unsafe { vld1q_u8_x3(TABLE.as_ptr()) };
    let mut encoded: usize = 0;
    for (pairs, target) in data
        .as_chunks::<32>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<48>().0)
    {
        // SAFETY: The `pairs` are 32 bytes.
        let pairs: uint8x16x2_t = unsafe { vld1q_u8_x2(pairs.as_ptr()) };
        let (a, b): ([uint8x8_t; 3], [uint8x8_t; 3]) = (digits(pairs.0), digits(pairs.1));
        let lookup = |i: usize| vqtbl3q_u8(chars, vcombine_u8(a[i], b[i]));
        let encoded_chars: uint8x16x3_t = uint8x16x3_t(lookup(0), lookup(1), lookup(2));
        // SAFETY: The `target` is 48 bytes.
        unsafe { vst3q_u8(target.as_mut_ptr().cast::<u8>(), encoded_chars) };
        encoded += 32;
    }
    let rest: (Option<&[u8; 16]>, Option<&mut [MaybeUninit<u8>; 24]>) = (
        data[encoded..].first_chunk::<16>(),
        target[encoded / 2 * 3..].first_chunk_mut::<24>(),
    );
    if let (Some(pairs), Some(target)) = rest {
        // SAFETY: The `pairs` are 16 bytes.
        let digits: [uint8x8_t; 3] = digits(unsafe { vld1q_u8(pairs.as_ptr()) });
        let lookup = |i: usize| vqtbl3_u8(chars, digits[i]);
        let encoded_chars: uint8x8x3_t = uint8x8x3_t(lookup(0), lookup(1), lookup(2));
        // SAFETY: The `target` is 24 bytes.
        unsafe { vst3_u8(target.as_mut_ptr().cast::<u8>(), encoded_chars) };
        encoded += 16;
    }
    encoded
}

/// Splits 8 big-endian pairs into their 3 digits, the least significant first.
#[inline]
#[target_feature(enable = "neon")]
fn digits(pairs: uint8x16_t) -> [uint8x8_t; 3] {
    let values: uint16x8_t = vreinterpretq_u16_u8(vrev16q_u8(pairs));
    // A value divides by 45 with an exact multiply by `2^21 / 45`.
    let low: uint16x8_t = vreinterpretq_u16_u32(vmull_n_u16(vget_low_u16(values), 46_604));
    let high: uint16x8_t = vreinterpretq_u16_u32(vmull_high_n_u16(values, 46_604));
    let high: uint16x8_t = vshrq_n_u16::<5>(vuzp2q_u16(low, high));
    // The quotient is less than `2^11`.
    // So it divides by 45 with an exact doubling multiply by `2^20 / 45`.
    let top: uint16x8_t = vreinterpretq_u16_s16(vshrq_n_s16::<5>(vqdmulhq_n_s16(
        vreinterpretq_s16_u16(high),
        23_302,
    )));
    [
        vmovn_u16(vmlsq_n_u16(values, high, 45)),
        vmovn_u16(vmlsq_n_u16(high, top, 45)),
        vmovn_u16(top),
    ]
}

/// Decodes the start of the data and gets how many chars it decoded.
///
/// # Note
/// - It decodes full blocks of 8 groups. So the number of chars is a multiple of 24.
/// - The `target` has room for 2 bytes per group.
/// - Invalid data decodes the same as with the scalar decoding.
/// - An invalid char is `0`. A group above `u16::MAX` wraps.
#[inline]
pub(crate) fn decode_groups(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() < MIN_GROUPS_LEN {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { decode_groups_neon(data, target) }
}

/// The NEON implementation of [decode_groups].
#[inline(never)]
#[target_feature(enable = "neon")]
fn decode_groups_neon(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let values: uint8x16x4_t = load_values();
    let mut decoded: usize = 0;
    for (groups, target) in data
        .as_chunks::<48>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<32>().0)
    {
        // SAFETY: The `groups` are 48 chars.
        let chars: uint8x16x3_t = unsafe { vld3q_u8(groups.as_ptr()) };
        let [low, high]: [uint16x8_t; 2] = group_values(digits_16(values, chars).0);
        let bytes: uint8x16x2_t = uint8x16x2_t(to_be_bytes(low), to_be_bytes(high));
        // SAFETY: The `target` is 32 bytes.
        unsafe { vst1q_u8_x2(target.as_mut_ptr().cast::<u8>(), bytes) };
        decoded += 48;
    }
    let rest: (Option<&[u8; 24]>, Option<&mut [MaybeUninit<u8>; 16]>) = (
        data[decoded..].first_chunk::<24>(),
        target[decoded / 3 * 2..].first_chunk_mut::<16>(),
    );
    if let (Some(groups), Some(target)) = rest {
        let [low, _]: [uint16x8_t; 2] = group_values(digits_16(values, load_8(groups)).0);
        // SAFETY: The `target` is 16 bytes.
        unsafe { vst1q_u8(target.as_mut_ptr().cast::<u8>(), to_be_bytes(low)) };
        decoded += 24;
    }
    decoded
}

/// Checks the start of the data and gets how many chars it checked.
///
/// # Note
/// - It checks full blocks of 8 groups. So the number of chars is a multiple of 24.
/// - It's `None` if a block has an invalid char or a group that doesn't fit in 2 bytes.
#[inline]
pub(crate) fn valid_groups(data: &[u8]) -> Option<usize> {
    if data.len() < MIN_VALID_LEN {
        return Some(0);
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { valid_groups_neon(data) }
}

/// The NEON implementation of [valid_groups].
#[inline(never)]
#[target_feature(enable = "neon")]
fn valid_groups_neon(data: &[u8]) -> Option<usize> {
    let values: uint8x16x4_t = load_values();
    // The checks fold into the min of the values plus 1 and the max of the 3rd values plus 1.
    // They also fold into the wrapped groups.
    let mut min: uint8x16_t = vdupq_n_u8(1);
    let mut max: uint8x16_t = vdupq_n_u8(1);
    let mut wrapped: uint16x8_t = vdupq_n_u16(0);
    let mut checked: usize = 0;
    for chunk in data.as_chunks::<48>().0.chunks(24) {
        for groups in chunk {
            // SAFETY: The `groups` are 48 chars.
            let chars: uint8x16x3_t = unsafe { vld3q_u8(groups.as_ptr()) };
            check_16(values, chars, &mut min, &mut max, &mut wrapped);
        }
        if is_invalid_state(min, max, wrapped) {
            return None;
        }
        checked += chunk.len() * 48;
    }
    if let Some(groups) = data[checked..].first_chunk::<24>() {
        check_16(values, load_8(groups), &mut min, &mut max, &mut wrapped);
        if is_invalid_state(min, max, wrapped) {
            return None;
        }
        checked += 24;
    }
    Some(checked)
}

/// Folds 16 groups into the running validity state.
#[inline]
#[target_feature(enable = "neon")]
fn check_16(
    values: uint8x16x4_t,
    chars: uint8x16x3_t,
    min: &mut uint8x16_t,
    max: &mut uint8x16_t,
    wrapped: &mut uint16x8_t,
) {
    let (digits, values): ([uint8x16_t; 3], [uint8x16_t; 3]) = digits_16(values, chars);
    *min = vminq_u8(*min, vminq_u8(values[0], vminq_u8(values[1], values[2])));
    *max = vmaxq_u8(*max, values[2]);
    *wrapped = vorrq_u16(*wrapped, wrapped_groups(digits));
}

/// Checks if the running validity state has an invalid char or group.
#[inline]
#[target_feature(enable = "neon")]
fn is_invalid_state(min: uint8x16_t, max: uint8x16_t, wrapped: uint16x8_t) -> bool {
    // A 3rd digit above 32 times 2025 is too big.
    // Below that, the group only wraps when it is too big.
    let too_big: uint8x16_t = vcgtq_u8(max, vdupq_n_u8(33));
    let invalid: uint8x16_t = vorrq_u8(
        vorrq_u8(vceqzq_u8(min), too_big),
        vreinterpretq_u8_u16(wrapped),
    );
    vmaxvq_u8(invalid) != 0
}

/// Loads the `VALUES` into registers.
#[inline]
#[target_feature(enable = "neon")]
fn load_values() -> uint8x16x4_t {
    // SAFETY: The `VALUES` are 64 bytes.
    unsafe { vld1q_u8_x4(VALUES.as_ptr()) }
}

/// Loads 8 groups as the first 8 of 16 groups.
///
/// # Note
/// - The other 8 are zeros.
#[inline]
#[target_feature(enable = "neon")]
fn load_8(groups: &[u8; 24]) -> uint8x16x3_t {
    // SAFETY: The `groups` are 24 chars.
    let chars: uint8x8x3_t = unsafe { vld3_u8(groups.as_ptr()) };
    let zeros: uint8x8_t = vdup_n_u8(b'0');
    uint8x16x3_t(
        vcombine_u8(chars.0, zeros),
        vcombine_u8(chars.1, zeros),
        vcombine_u8(chars.2, zeros),
    )
}

/// Maps the 3 chars of 16 groups to their digits and to their values plus 1.
///
/// # Note
/// - An invalid char is `0` in both.
#[inline]
#[target_feature(enable = "neon")]
fn digits_16(values: uint8x16x4_t, chars: uint8x16x3_t) -> ([uint8x16_t; 3], [uint8x16_t; 3]) {
    let lookup = |chars: uint8x16_t| vqtbl4q_u8(values, vsubq_u8(chars, vdupq_n_u8(b' ')));
    let values: [uint8x16_t; 3] = [lookup(chars.0), lookup(chars.1), lookup(chars.2)];
    let one: uint8x16_t = vdupq_n_u8(1);
    (
        values.map(|values: uint8x16_t| vqsubq_u8(values, one)),
        values,
    )
}

/// Gets the values of 16 groups from their 3 digits.
///
/// # Note
/// - The values wrap above `u16::MAX` like the scalar decoder.
#[inline]
#[target_feature(enable = "neon")]
fn group_values(digits: [uint8x16_t; 3]) -> [uint16x8_t; 2] {
    let value = |digits: [uint8x8_t; 3]| {
        let low: uint16x8_t = vmlal_u8(vmovl_u8(digits[0]), digits[1], vdup_n_u8(45));
        vmlaq_n_u16(low, vmovl_u8(digits[2]), 2025)
    };
    [
        value(digits.map(|d: uint8x16_t| vget_low_u8(d))),
        value(digits.map(|d: uint8x16_t| vget_high_u8(d))),
    ]
}

/// Gets a mask of the groups that wrap above `u16::MAX`.
///
/// # Note
/// - Each lane is for 2 of the 16 groups.
/// - The mask is only right for the groups with 3rd digits of at most 32.
#[inline]
#[target_feature(enable = "neon")]
fn wrapped_groups(digits: [uint8x16_t; 3]) -> uint16x8_t {
    let wrapped = |digits: [uint8x8_t; 3]| {
        let low: uint16x8_t = vmlal_u8(vmovl_u8(digits[0]), digits[1], vdup_n_u8(45));
        vcltq_u16(vmlaq_n_u16(low, vmovl_u8(digits[2]), 2025), low)
    };
    vorrq_u16(
        wrapped(digits.map(|d: uint8x16_t| vget_low_u8(d))),
        wrapped(digits.map(|d: uint8x16_t| vget_high_u8(d))),
    )
}

/// Gets the big-endian bytes of 8 values.
#[inline]
#[target_feature(enable = "neon")]
fn to_be_bytes(values: uint16x8_t) -> uint8x16_t {
    vrev16q_u8(vreinterpretq_u8_u16(values))
}

/// Creates the `TABLE`.
const fn table() -> [u8; 48] {
    let mut table: [u8; 48] = [0; 48];
    let mut i: usize = 0;
    while i < CHARS.len() {
        table[i] = CHARS[i];
        i += 1;
    }
    table
}
