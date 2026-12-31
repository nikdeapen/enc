use crate::util::HIGH_NIBBLE_BITS;
use core::arch::aarch64::{
    uint8x16_t, uint8x16x4_t, vandq_u8, vdupq_n_u8, vld1q_u8, vld1q_u8_x4, vminq_u8, vminvq_u8,
    vqtbl1q_u8, vshrq_n_u8,
};

/// Checks if the full 64-byte blocks of the `data` are chars in the `low_bits`.
///
/// Returns the number of `data` bytes checked, or `None` if a block has a char that isn't.
///
/// # Note
/// - The `low_bits` are the bits of the high nibbles of the chars, by low nibble.
#[inline]
pub(crate) fn check_char_blocks(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { check_char_blocks_neon(low_bits, data) }
}

/// The `check_char_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn check_char_blocks_neon(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    if blocks.is_empty() {
        return Some(0);
    }

    // SAFETY: Both tables are 16 bytes.
    let (low_bits, high_bits): (uint8x16_t, uint8x16_t) = unsafe {
        (
            vld1q_u8(low_bits.as_ptr()),
            vld1q_u8(HIGH_NIBBLE_BITS.as_ptr()),
        )
    };
    for block in blocks {
        if vminvq_u8(block_bits(low_bits, high_bits, block)) == 0 {
            return None;
        }
    }
    Some(blocks.len() * 64)
}

/// Gets the lowest bits of the chars of the 64-byte `block` by lane.
///
/// A lane is `0` if it has a char that isn't in the `low_bits`.
#[inline]
#[target_feature(enable = "neon")]
fn block_bits(low_bits: uint8x16_t, high_bits: uint8x16_t, block: &[u8; 64]) -> uint8x16_t {
    // SAFETY: The `block` is 64 bytes.
    let chars: uint8x16x4_t = unsafe { vld1q_u8_x4(block.as_ptr()) };
    vminq_u8(
        vminq_u8(
            char_bits(low_bits, high_bits, chars.0),
            char_bits(low_bits, high_bits, chars.1),
        ),
        vminq_u8(
            char_bits(low_bits, high_bits, chars.2),
            char_bits(low_bits, high_bits, chars.3),
        ),
    )
}

/// Gets the bits of each of the 16 `chars`, which are `0` for a char that isn't in the `low_bits`.
#[inline]
#[target_feature(enable = "neon")]
fn char_bits(low_bits: uint8x16_t, high_bits: uint8x16_t, chars: uint8x16_t) -> uint8x16_t {
    let low: uint8x16_t = vqtbl1q_u8(low_bits, vandq_u8(chars, vdupq_n_u8(0x0F)));
    let high: uint8x16_t = vqtbl1q_u8(high_bits, vshrq_n_u8::<4>(chars));
    vandq_u8(low, high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::char_check::{assert_char_at_each_index, assert_full_blocks};

    #[test]
    fn checks_full_blocks() {
        assert_full_blocks(check_char_blocks);
    }

    #[test]
    fn checks_a_char_at_each_index() {
        assert_char_at_each_index(check_char_blocks);
    }
}
