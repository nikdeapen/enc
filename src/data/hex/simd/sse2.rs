#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_cmpgt_epi8, _mm_loadu_si128, _mm_or_si128,
    _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_slli_epi16, _mm_srli_epi16,
    _mm_storeu_si128, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_cmpgt_epi8, _mm_loadu_si128, _mm_or_si128,
    _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_slli_epi16, _mm_srli_epi16,
    _mm_storeu_si128, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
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
    // SAFETY: SSE2 is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { encode_blocks_sse2(chars, data, target) }
}

/// The `encode_blocks` implementation, which needs SSE2 to call the intrinsics.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_blocks_sse2(chars: &[u8; 16], data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(target.len() >= data.len() * 2);

    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    let targets: &mut [[MaybeUninit<u8>; 32]] = target.as_chunks_mut::<32>().0;
    let mask: __m128i = _mm_set1_epi8(0x0F);
    // The letters start right after `9` in a hex table, so this is the gap from `9` to the first letter.
    let gap: __m128i = _mm_set1_epi8((chars[10] - b'9' - 1) as i8);

    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        // SAFETY: The `block` is 16 bytes, and the load is unaligned.
        let bytes: __m128i = unsafe { _mm_loadu_si128(block.as_ptr().cast::<__m128i>()) };
        let high: __m128i = encode_nibbles(_mm_and_si128(_mm_srli_epi16::<4>(bytes), mask), gap);
        let low: __m128i = encode_nibbles(_mm_and_si128(bytes, mask), gap);
        let target: *mut __m128i = target.as_mut_ptr().cast::<__m128i>();
        // SAFETY: The `target` is 32 bytes, and the stores are unaligned.
        unsafe {
            _mm_storeu_si128(target, _mm_unpacklo_epi8(high, low));
            _mm_storeu_si128(target.add(1), _mm_unpackhi_epi8(high, low));
        }
    }

    blocks.len().min(targets.len()) * 16
}

/// Encodes each of the `nibbles` as a hex char with the `gap` from `9` to the first letter.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_nibbles(nibbles: __m128i, gap: __m128i) -> __m128i {
    let letters: __m128i = _mm_and_si128(_mm_cmpgt_epi8(nibbles, _mm_set1_epi8(9)), gap);
    _mm_add_epi8(_mm_add_epi8(nibbles, _mm_set1_epi8(b'0' as i8)), letters)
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
    // SAFETY: SSE2 is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { decode_blocks_sse2(data, target) }
}

/// The `decode_blocks` implementation, which needs SSE2 to call the intrinsics.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_blocks_sse2(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(target.len() * 2 >= data.len());

    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    let targets: &mut [[MaybeUninit<u8>; 16]] = target.as_chunks_mut::<16>().0;

    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        let block: *const __m128i = block.as_ptr().cast::<__m128i>();
        // SAFETY: The `block` is 32 bytes, and the loads are unaligned.
        let (first, second): (__m128i, __m128i) =
            unsafe { (_mm_loadu_si128(block), _mm_loadu_si128(block.add(1))) };
        let bytes: __m128i = _mm_packus_epi16(decode_pairs(first), decode_pairs(second));
        // SAFETY: The `target` is 16 bytes, and the store is unaligned.
        unsafe { _mm_storeu_si128(target.as_mut_ptr().cast::<__m128i>(), bytes) };
    }

    blocks.len().min(targets.len()) * 32
}

/// Decodes the 8 char pairs of the `chars` into the low byte of each 16-bit lane.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_pairs(chars: __m128i) -> __m128i {
    // Each char decodes as `(c & 0x0F) + 9 * (c >> 6)`, and `c >> 6` is at most `3` so `9 * x` is `(x << 3) + x`.
    let low_bits: __m128i = _mm_and_si128(chars, _mm_set1_epi8(0x0F));
    let top_bits: __m128i = _mm_and_si128(_mm_srli_epi16::<6>(chars), _mm_set1_epi8(0x03));
    let nines: __m128i = _mm_add_epi8(_mm_slli_epi16::<3>(top_bits), top_bits);
    let nibbles: __m128i = _mm_add_epi8(low_bits, nines);

    // Each lane holds the high nibble in its low byte & the low nibble in its high byte.
    let high: __m128i = _mm_slli_epi16::<4>(_mm_and_si128(nibbles, _mm_set1_epi16(0x00FF)));
    let low: __m128i = _mm_srli_epi16::<8>(nibbles);
    // The mask drops the bits a `u8` shift would drop, so the pack never saturates.
    _mm_and_si128(_mm_or_si128(high, low), _mm_set1_epi16(0x00FF))
}
