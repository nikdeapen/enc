use crate::util::{HIGH_NIBBLE_BITS, has_ssse3};
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_and_si128, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
    _mm_set1_epi8, _mm_setzero_si128, _mm_shuffle_epi8, _mm_srli_epi16,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_and_si128, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
    _mm_set1_epi8, _mm_setzero_si128, _mm_shuffle_epi8, _mm_srli_epi16,
};

/// Checks if the full 64-byte blocks of the `data` are chars in the `low_bits`.
///
/// Returns the number of `data` bytes checked, or `None` if a block has a char that isn't.
///
/// # Note
/// - The `low_bits` are the bits of the high nibbles of the chars, by low nibble.
/// - A CPU without SSSE3 checks none of the `data`.
#[inline]
pub(crate) fn check_char_blocks(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    if data.len() >= 64 && has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { check_char_blocks_ssse3(low_bits, data) }
    } else {
        Some(0)
    }
}

/// The `check_char_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn check_char_blocks_ssse3(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    // SAFETY: Both tables are 16 bytes, and the loads are unaligned.
    let (low_bits, high_bits): (__m128i, __m128i) = unsafe {
        (
            _mm_loadu_si128(low_bits.as_ptr().cast::<__m128i>()),
            _mm_loadu_si128(HIGH_NIBBLE_BITS.as_ptr().cast::<__m128i>()),
        )
    };
    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    for block in blocks {
        let mut invalid: __m128i = _mm_setzero_si128();
        for chars in block.as_chunks::<16>().0 {
            // SAFETY: The `chars` are 16 bytes, and the load is unaligned.
            let chars: __m128i = unsafe { _mm_loadu_si128(chars.as_ptr().cast::<__m128i>()) };
            invalid = _mm_or_si128(invalid, invalid_chars(low_bits, high_bits, chars));
        }
        if _mm_movemask_epi8(invalid) != 0 {
            return None;
        }
    }
    Some(blocks.len() * 64)
}

/// Checks which of the 16 `chars` are not in the `low_bits`.
#[inline]
#[target_feature(enable = "ssse3")]
fn invalid_chars(low_bits: __m128i, high_bits: __m128i, chars: __m128i) -> __m128i {
    let nibble: __m128i = _mm_set1_epi8(0x0F);
    let low: __m128i = _mm_shuffle_epi8(low_bits, _mm_and_si128(chars, nibble));
    let high: __m128i =
        _mm_shuffle_epi8(high_bits, _mm_and_si128(_mm_srli_epi16::<4>(chars), nibble));
    _mm_cmpeq_epi8(_mm_and_si128(low, high), _mm_setzero_si128())
}

#[cfg(test)]
#[cfg(not(miri))]
mod tests {
    use super::*;
    use crate::util::char_check::{assert_char_at_each_index, assert_full_blocks};

    #[test]
    fn checks_full_blocks() {
        if has_ssse3() {
            assert_full_blocks(check_char_blocks);
        }
    }

    #[test]
    fn checks_a_char_at_each_index() {
        if has_ssse3() {
            assert_char_at_each_index(check_char_blocks);
        }
    }
}
