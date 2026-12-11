use crate::data::hex::simd::sse2;
use crate::data::util::has_avx2;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m256i, _mm256_add_epi8, _mm256_and_si256, _mm256_cmpgt_epi8, _mm256_loadu_si256,
    _mm256_or_si256, _mm256_packus_epi16, _mm256_permute4x64_epi64, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_slli_epi16, _mm256_srli_epi16, _mm256_storeu_si256,
    _mm256_unpackhi_epi8, _mm256_unpacklo_epi8,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m256i, _mm256_add_epi8, _mm256_and_si256, _mm256_cmpgt_epi8, _mm256_loadu_si256,
    _mm256_or_si256, _mm256_packus_epi16, _mm256_permute4x64_epi64, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_slli_epi16, _mm256_srli_epi16, _mm256_storeu_si256,
    _mm256_unpackhi_epi8, _mm256_unpacklo_epi8,
};
use core::mem::MaybeUninit;

/// The permute of the 8-byte quarters `[q0, q1, q2, q3]` into `[q0, q2, q1, q3]`, & back.
///
/// # Note
/// - The unpacks & packs work within each 16-byte lane, so the quarters are crossed before or after them.
const CROSS_QUARTERS: i32 = 0b11_01_10_00;

/// Encodes the full 16-byte blocks of the `data` into the `target` with the hex `chars`, 32 bytes at a time with AVX2.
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
    if data.len() >= 32 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { encode_blocks_avx2(chars, data, target) }
    } else {
        sse2::encode_blocks(chars, data, target)
    }
}

/// The `encode_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn encode_blocks_avx2(chars: &[u8; 16], data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(target.len() >= data.len() * 2);

    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    let targets: &mut [[MaybeUninit<u8>; 64]] = target.as_chunks_mut::<64>().0;
    let mask: __m256i = _mm256_set1_epi8(0x0F);
    // The letters start right after `9` in a hex table, so this is the gap from `9` to the first letter.
    let gap: __m256i = _mm256_set1_epi8((chars[10] - b'9' - 1) as i8);

    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        // SAFETY: The `block` is 32 bytes, and the load is unaligned.
        let bytes: __m256i = unsafe { _mm256_loadu_si256(block.as_ptr().cast::<__m256i>()) };
        let bytes: __m256i = _mm256_permute4x64_epi64::<CROSS_QUARTERS>(bytes);
        let high: __m256i =
            encode_nibbles(_mm256_and_si256(_mm256_srli_epi16::<4>(bytes), mask), gap);
        let low: __m256i = encode_nibbles(_mm256_and_si256(bytes, mask), gap);
        let target: *mut __m256i = target.as_mut_ptr().cast::<__m256i>();
        // SAFETY: The `target` is 64 bytes, and the stores are unaligned.
        unsafe {
            _mm256_storeu_si256(target, _mm256_unpacklo_epi8(high, low));
            _mm256_storeu_si256(target.add(1), _mm256_unpackhi_epi8(high, low));
        }
    }

    let encoded: usize = blocks.len().min(targets.len()) * 32;
    // SAFETY: The encoded bytes are in the `data`, & their chars are in the `target`.
    let (data, target): (&[u8], &mut [MaybeUninit<u8>]) = unsafe {
        (
            data.get_unchecked(encoded..),
            target.get_unchecked_mut(encoded * 2..),
        )
    };
    encoded + sse2::encode_blocks(chars, data, target)
}

/// Encodes each of the `nibbles` as a hex char with the `gap` from `9` to the first letter.
#[inline]
#[target_feature(enable = "avx2")]
fn encode_nibbles(nibbles: __m256i, gap: __m256i) -> __m256i {
    let letters: __m256i = _mm256_and_si256(_mm256_cmpgt_epi8(nibbles, _mm256_set1_epi8(9)), gap);
    _mm256_add_epi8(
        _mm256_add_epi8(nibbles, _mm256_set1_epi8(b'0' as i8)),
        letters,
    )
}

/// Decodes the full 32-byte blocks of the `data` into the `target`, 64 bytes at a time with AVX2.
///
/// Returns the number of `data` bytes decoded.
///
/// # Note
/// - The `target` must hold at least half the `data` length.
/// - Each char is decoded like `Hex::decode_byte` decodes it, so invalid data decodes the same as the scalar decoding.
#[inline]
pub(crate) fn decode_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() >= 64 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { decode_blocks_avx2(data, target) }
    } else {
        sse2::decode_blocks(data, target)
    }
}

/// The `decode_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn decode_blocks_avx2(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(target.len() * 2 >= data.len());

    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    let targets: &mut [[MaybeUninit<u8>; 32]] = target.as_chunks_mut::<32>().0;

    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        let block: *const __m256i = block.as_ptr().cast::<__m256i>();
        // SAFETY: The `block` is 64 bytes, and the loads are unaligned.
        let (first, second): (__m256i, __m256i) =
            unsafe { (_mm256_loadu_si256(block), _mm256_loadu_si256(block.add(1))) };
        let bytes: __m256i = _mm256_packus_epi16(decode_pairs(first), decode_pairs(second));
        let bytes: __m256i = _mm256_permute4x64_epi64::<CROSS_QUARTERS>(bytes);
        // SAFETY: The `target` is 32 bytes, and the store is unaligned.
        unsafe { _mm256_storeu_si256(target.as_mut_ptr().cast::<__m256i>(), bytes) };
    }

    let decoded: usize = blocks.len().min(targets.len()) * 64;
    // SAFETY: The decoded chars are in the `data`, & their bytes are in the `target`.
    let (data, target): (&[u8], &mut [MaybeUninit<u8>]) = unsafe {
        (
            data.get_unchecked(decoded..),
            target.get_unchecked_mut(decoded / 2..),
        )
    };
    decoded + sse2::decode_blocks(data, target)
}

/// Decodes the 16 char pairs of the `chars` into the low byte of each 16-bit lane.
#[inline]
#[target_feature(enable = "avx2")]
fn decode_pairs(chars: __m256i) -> __m256i {
    // Each char decodes as `(c & 0x0F) + 9 * (c >> 6)`, and `c >> 6` is at most `3` so `9 * x` is `(x << 3) + x`.
    let low_bits: __m256i = _mm256_and_si256(chars, _mm256_set1_epi8(0x0F));
    let top_bits: __m256i = _mm256_and_si256(_mm256_srli_epi16::<6>(chars), _mm256_set1_epi8(0x03));
    let nines: __m256i = _mm256_add_epi8(_mm256_slli_epi16::<3>(top_bits), top_bits);
    let nibbles: __m256i = _mm256_add_epi8(low_bits, nines);

    // Each lane holds the high nibble in its low byte & the low nibble in its high byte.
    let high: __m256i =
        _mm256_slli_epi16::<4>(_mm256_and_si256(nibbles, _mm256_set1_epi16(0x00FF)));
    let low: __m256i = _mm256_srli_epi16::<8>(nibbles);
    // The mask drops the bits a `u8` shift would drop, so the pack never saturates.
    _mm256_and_si256(_mm256_or_si256(high, low), _mm256_set1_epi16(0x00FF))
}
