#[cfg(target_feature = "sse2")]
use crate::hex::simd::sse2;
use crate::util::has_avx2;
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

/// The permute of the 8-byte quarters `[q0, q1, q2, q3]` into `[q0, q2, q1, q3]`, and back.
///
/// # Note
/// - The unpacks and packs work within each 16-byte lane.
/// - So the quarters are crossed before or after them.
const CROSS_QUARTERS: i32 = 0b11_01_10_00;

/// Encodes the `data` into the `target` with the hex `chars`, 32 bytes at a time with AVX2.
///
/// Returns the number of `data` bytes encoded.
/// It is all of them, or none if there are fewer than 4.
///
/// # Note
/// - The `target` must hold at least twice the `data` length.
/// - The full 32-byte blocks are encoded, and then the last 32 bytes, which overlap them.
/// - Shorter data is encoded with SSE2, as is all of the data on a CPU without AVX2.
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
        #[cfg(target_feature = "sse2")]
        {
            sse2::encode_blocks(chars, data, target)
        }
        #[cfg(not(target_feature = "sse2"))]
        {
            0
        }
    }
}

/// The `encode_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn encode_blocks_avx2(chars: &[u8; 16], data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(data.len() >= 32 && target.len() >= data.len() * 2);

    // The letters start right after `9` in a hex table.
    // So this is the gap from `9` to the first letter.
    let gap: __m256i = _mm256_set1_epi8((chars[10] - b'9' - 1) as i8);
    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    let targets: &mut [[MaybeUninit<u8>; 64]] = target.as_chunks_mut::<64>().0;
    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        encode_32(gap, block, target);
    }
    let len: usize = data.len();
    if !len.is_multiple_of(32) {
        encode_32(gap, &data[len - 32..], &mut target[(len - 32) * 2..]);
    }
    len
}

/// Encodes the 32 bytes at the start of the `data` into the 64 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "avx2")]
fn encode_32(gap: __m256i, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 32 bytes, which the index checks, and the load is unaligned.
    let bytes: __m256i = unsafe { _mm256_loadu_si256(data[..32].as_ptr().cast::<__m256i>()) };
    let bytes: __m256i = _mm256_permute4x64_epi64::<CROSS_QUARTERS>(bytes);
    let mask: __m256i = _mm256_set1_epi8(0x0F);
    let high: __m256i = encode_nibbles(_mm256_and_si256(_mm256_srli_epi16::<4>(bytes), mask), gap);
    let low: __m256i = encode_nibbles(_mm256_and_si256(bytes, mask), gap);
    let target: *mut __m256i = target[..64].as_mut_ptr().cast::<__m256i>();
    // SAFETY: The slice is 64 bytes, which the index checks, and the stores are unaligned.
    unsafe {
        _mm256_storeu_si256(target, _mm256_unpacklo_epi8(high, low));
        _mm256_storeu_si256(target.add(1), _mm256_unpackhi_epi8(high, low));
    }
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

/// Decodes the `data` into the `target`, 64 chars at a time with AVX2.
///
/// Returns the number of `data` bytes decoded.
/// It is all of them, or none if there are fewer than 8.
///
/// # Note
/// - The `data` length must be even.
/// - The `target` must hold at least half of it.
/// - Each char is decoded like `Hex::decode_byte` decodes it.
/// - So invalid data decodes the same as the scalar decoding.
/// - The full 64-char blocks are decoded, and then the last 64 chars, which overlap them.
/// - Shorter data is decoded with SSE2, as is all of the data on a CPU without AVX2.
#[inline]
pub(crate) fn decode_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() >= 64 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { decode_blocks_avx2(data, target) }
    } else {
        #[cfg(target_feature = "sse2")]
        {
            sse2::decode_blocks(data, target)
        }
        #[cfg(not(target_feature = "sse2"))]
        {
            0
        }
    }
}

/// The `decode_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn decode_blocks_avx2(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(data.len() >= 64 && data.len().is_multiple_of(2));
    debug_assert!(target.len() * 2 >= data.len());

    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    let targets: &mut [[MaybeUninit<u8>; 32]] = target.as_chunks_mut::<32>().0;
    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        decode_64(block, target);
    }
    let len: usize = data.len();
    if !len.is_multiple_of(64) {
        decode_64(&data[len - 64..], &mut target[(len - 64) / 2..]);
    }
    len
}

/// Decodes the 64 chars at the start of the `data` into the 32 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "avx2")]
fn decode_64(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let chars: *const __m256i = data[..64].as_ptr().cast::<__m256i>();
    // SAFETY: The slice is 64 bytes, which the index checks, and the loads are unaligned.
    let (first, second): (__m256i, __m256i) =
        unsafe { (_mm256_loadu_si256(chars), _mm256_loadu_si256(chars.add(1))) };
    let bytes: __m256i = _mm256_packus_epi16(decode_pairs(first), decode_pairs(second));
    let bytes: __m256i = _mm256_permute4x64_epi64::<CROSS_QUARTERS>(bytes);
    // SAFETY: The slice is 32 bytes, which the index checks, and the store is unaligned.
    unsafe { _mm256_storeu_si256(target[..32].as_mut_ptr().cast::<__m256i>(), bytes) };
}

/// Decodes the 16 char pairs of the `chars` into the low byte of each 16-bit lane.
#[inline]
#[target_feature(enable = "avx2")]
fn decode_pairs(chars: __m256i) -> __m256i {
    // Each char decodes as `(c & 0x0F) + 9 * (c >> 6)`.
    // The `c >> 6` is at most `3`, so `9 * x` is `(x << 3) + x`.
    let low_bits: __m256i = _mm256_and_si256(chars, _mm256_set1_epi8(0x0F));
    let top_bits: __m256i = _mm256_and_si256(_mm256_srli_epi16::<6>(chars), _mm256_set1_epi8(0x03));
    let nines: __m256i = _mm256_add_epi8(_mm256_slli_epi16::<3>(top_bits), top_bits);
    let nibbles: __m256i = _mm256_add_epi8(low_bits, nines);

    // Each lane holds the high nibble in its low byte and the low nibble in its high byte.
    let high: __m256i =
        _mm256_slli_epi16::<4>(_mm256_and_si256(nibbles, _mm256_set1_epi16(0x00FF)));
    let low: __m256i = _mm256_srli_epi16::<8>(nibbles);
    // The mask drops the bits a `u8` shift would drop, so the pack never saturates.
    _mm256_and_si256(_mm256_or_si256(high, low), _mm256_set1_epi16(0x00FF))
}
