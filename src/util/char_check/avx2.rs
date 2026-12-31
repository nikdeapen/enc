use crate::util::char_check::ssse3;
use crate::util::{HIGH_NIBBLE_BITS, has_avx2};
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m256i, _mm_loadu_si128, _mm256_and_si256, _mm256_broadcastsi128_si256, _mm256_cmpeq_epi8,
    _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_or_si256, _mm256_set1_epi8,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_srli_epi16,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m256i, _mm_loadu_si128, _mm256_and_si256, _mm256_broadcastsi128_si256, _mm256_cmpeq_epi8,
    _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_or_si256, _mm256_set1_epi8,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_srli_epi16,
};

/// Checks if the full 64-byte blocks of the `data` are chars in the `low_bits`.
///
/// The chars are checked 32 at a time with AVX2.
///
/// Returns the number of `data` bytes checked, or `None` if a block has a char that isn't.
///
/// # Note
/// - The `low_bits` are the bits of the high nibbles of the chars, by low nibble.
/// - A CPU without AVX2 checks the blocks with SSSE3.
/// - A CPU without either checks none of the `data`.
#[inline]
pub(crate) fn check_char_blocks(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    if data.len() >= 64 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { check_char_blocks_avx2(low_bits, data) }
    } else {
        ssse3::check_char_blocks(low_bits, data)
    }
}

/// The `check_char_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn check_char_blocks_avx2(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    // SAFETY: Both tables are 16 bytes, and the loads are unaligned.
    let (low_bits, high_bits): (__m256i, __m256i) = unsafe {
        (
            _mm256_broadcastsi128_si256(_mm_loadu_si128(low_bits.as_ptr().cast())),
            _mm256_broadcastsi128_si256(_mm_loadu_si128(HIGH_NIBBLE_BITS.as_ptr().cast())),
        )
    };
    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    for block in blocks {
        let mut invalid: __m256i = _mm256_setzero_si256();
        for chars in block.as_chunks::<32>().0 {
            // SAFETY: The `chars` are 32 bytes, and the load is unaligned.
            let chars: __m256i = unsafe { _mm256_loadu_si256(chars.as_ptr().cast::<__m256i>()) };
            invalid = _mm256_or_si256(invalid, invalid_chars(low_bits, high_bits, chars));
        }
        if _mm256_movemask_epi8(invalid) != 0 {
            return None;
        }
    }
    Some(blocks.len() * 64)
}

/// Checks which of the 32 `chars` are not in the `low_bits`.
#[inline]
#[target_feature(enable = "avx2")]
fn invalid_chars(low_bits: __m256i, high_bits: __m256i, chars: __m256i) -> __m256i {
    let nibble: __m256i = _mm256_set1_epi8(0x0F);
    let low: __m256i = _mm256_shuffle_epi8(low_bits, _mm256_and_si256(chars, nibble));
    let high: __m256i = _mm256_shuffle_epi8(
        high_bits,
        _mm256_and_si256(_mm256_srli_epi16::<4>(chars), nibble),
    );
    _mm256_cmpeq_epi8(_mm256_and_si256(low, high), _mm256_setzero_si256())
}

#[cfg(test)]
#[cfg(not(miri))]
mod tests {
    use super::*;
    use crate::util::char_check::{assert_char_at_each_index, assert_full_blocks};

    #[test]
    fn checks_full_blocks() {
        if has_avx2() {
            assert_full_blocks(check_char_blocks);
        }
    }

    #[test]
    fn checks_a_char_at_each_index() {
        if has_avx2() {
            assert_char_at_each_index(check_char_blocks);
        }
    }
}
