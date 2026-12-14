use crate::base_64::Base64;
use crate::base_64::simd::ssse3;
use crate::util::has_avx2;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, __m256i, _mm_loadu_si128, _mm256_add_epi8, _mm256_and_si256, _mm256_andnot_si256,
    _mm256_broadcastsi128_si256, _mm256_castsi128_si256, _mm256_cmpeq_epi8, _mm256_cmpgt_epi8,
    _mm256_inserti128_si256, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_maddubs_epi16,
    _mm256_mulhi_epu16, _mm256_mullo_epi16, _mm256_or_si256, _mm256_permutevar8x32_epi32,
    _mm256_set1_epi8, _mm256_set1_epi32, _mm256_setr_epi32, _mm256_shuffle_epi8, _mm256_srli_epi16,
    _mm256_storeu_si256, _mm256_subs_epu8,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, __m256i, _mm_loadu_si128, _mm256_add_epi8, _mm256_and_si256, _mm256_andnot_si256,
    _mm256_broadcastsi128_si256, _mm256_castsi128_si256, _mm256_cmpeq_epi8, _mm256_cmpgt_epi8,
    _mm256_inserti128_si256, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_maddubs_epi16,
    _mm256_mulhi_epu16, _mm256_mullo_epi16, _mm256_or_si256, _mm256_permutevar8x32_epi32,
    _mm256_set1_epi8, _mm256_set1_epi32, _mm256_setr_epi32, _mm256_shuffle_epi8, _mm256_srli_epi16,
    _mm256_storeu_si256, _mm256_subs_epu8,
};
use core::mem::MaybeUninit;

/// Encodes the `data` into the `target` with the `base_64` config, without padding.
///
/// It encodes 24 bytes at a time with AVX2.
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
    if data.len() >= 32 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { encode_blocks_avx2(base_64, data, target) }
    } else {
        ssse3::encode_blocks(base_64, data, target)
    }
}

/// The `encode_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn encode_blocks_avx2(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let offsets: __m128i = ssse3::char_offsets(base_64);
    let wide_offsets: __m256i = _mm256_broadcastsi128_si256(offsets);
    let shuffle: __m256i = _mm256_broadcastsi128_si256(ssse3::group_shuffle());
    let mut encoded: usize = 0;
    // Each half is a 16-byte load of a 12-byte block.
    // So the loop stops once fewer than 28 bytes are left.
    for (block, target) in data
        .windows(28)
        .step_by(24)
        .zip(target.as_chunks_mut::<32>().0)
    {
        let bytes: __m256i = load_halves(&block[..16], &block[12..]);
        let chars: __m256i = encode_chars(encode_indices(bytes, shuffle), wide_offsets);
        // SAFETY: The `target` is 32 bytes, and the store is unaligned.
        unsafe { _mm256_storeu_si256(target.as_mut_ptr().cast::<__m256i>(), chars) };
        encoded += 24;
    }
    ssse3::encode_rest(offsets, data, encoded, target)
}

/// Loads the 16 bytes of the `low` slice into the low half.
///
/// The 16 bytes of the `high` slice go into the high half.
#[inline]
#[target_feature(enable = "avx2")]
fn load_halves(low: &[u8], high: &[u8]) -> __m256i {
    // SAFETY: Both slices have at least 16 bytes, and the loads are unaligned.
    let (low, high): (__m128i, __m128i) = unsafe {
        (
            _mm_loadu_si128(low[..16].as_ptr().cast::<__m128i>()),
            _mm_loadu_si128(high[..16].as_ptr().cast::<__m128i>()),
        )
    };
    _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(low), high)
}

/// Splits the 8 groups the `shuffle` picks from the halves of the `bytes`.
///
/// Returns the 32 6-bit char indices.
#[inline]
#[target_feature(enable = "avx2")]
fn encode_indices(bytes: __m256i, shuffle: __m256i) -> __m256i {
    // Each 32-bit lane gets the bytes `[b, a, c, b]` of its group.
    // So the multiplies can shift each index into place.
    let bytes: __m256i = _mm256_shuffle_epi8(bytes, shuffle);
    let high: __m256i = _mm256_and_si256(bytes, _mm256_set1_epi32(0x0FC0_FC00));
    let high: __m256i = _mm256_mulhi_epu16(high, _mm256_set1_epi32(0x0400_0040));
    let low: __m256i = _mm256_and_si256(bytes, _mm256_set1_epi32(0x003F_03F0));
    let low: __m256i = _mm256_mullo_epi16(low, _mm256_set1_epi32(0x0100_0010));
    _mm256_or_si256(high, low)
}

/// Encodes the 32 char `indices` as chars with the `offsets`.
#[inline]
#[target_feature(enable = "avx2")]
fn encode_chars(indices: __m256i, offsets: __m256i) -> __m256i {
    // The group is 0 for `a-z` and 1 to 10 for `0-9`.
    // It is 11 and 12 for the 63rd and 64th chars and 13 for `A-Z`.
    let groups: __m256i = _mm256_subs_epu8(indices, _mm256_set1_epi8(51));
    let upper: __m256i = _mm256_cmpgt_epi8(_mm256_set1_epi8(26), indices);
    let groups: __m256i = _mm256_or_si256(groups, _mm256_and_si256(upper, _mm256_set1_epi8(13)));
    _mm256_add_epi8(indices, _mm256_shuffle_epi8(offsets, groups))
}

/// The constants to decode chars with a config, in both halves.
#[derive(Copy, Clone)]
struct Decoding {
    shifts: __m256i,
    c63: __m256i,
    c64: __m256i,
}

/// Decodes the unpadded `data` into the `target` with the `base_64` config.
///
/// It decodes 32 chars at a time with AVX2.
///
/// Returns the number of `data` bytes decoded.
///
/// # Note
/// - The `target` length must be exactly the decoded length.
/// - Chars decode like `Base64::decode_char`, so invalid data decodes the same as the scalar one.
#[inline]
pub(crate) fn decode_blocks(
    base_64: &Base64,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() >= 64 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { decode_blocks_avx2(base_64, data, target) }
    } else {
        ssse3::decode_blocks(base_64, data, target)
    }
}

/// The `decode_blocks` implementation, which needs AVX2 to call the intrinsics.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn decode_blocks_avx2(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let narrow: ssse3::Decoding = ssse3::Decoding::new(base_64);
    let decoding: Decoding = Decoding {
        shifts: _mm256_broadcastsi128_si256(narrow.shifts),
        c63: _mm256_broadcastsi128_si256(narrow.c63),
        c64: _mm256_broadcastsi128_si256(narrow.c64),
    };
    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    // Each block is stored as 32 bytes, so the last block is left for the 12-byte stores.
    let count: usize = blocks.len().min(target.len().saturating_sub(8) / 24);
    for (i, block) in blocks[..count].iter().enumerate() {
        // SAFETY: The `block` is 32 bytes, and the load is unaligned.
        let chars: __m256i = unsafe { _mm256_loadu_si256(block.as_ptr().cast::<__m256i>()) };
        // SAFETY: The store ends at `i * 24 + 32`, which is at most `count * 24 + 8`.
        // So it's in the `target`.
        let target: *mut __m256i = unsafe { target.as_mut_ptr().add(i * 24).cast::<__m256i>() };
        // SAFETY: The `target` has 32 bytes, and the store is unaligned.
        unsafe { _mm256_storeu_si256(target, pack_values(decode_chars(decoding, chars))) };
    }
    ssse3::decode_rest(narrow, data, count * 32, target)
}

/// Decodes the 32 `chars` as 6-bit values.
#[inline]
#[target_feature(enable = "avx2")]
fn decode_chars(decoding: Decoding, chars: __m256i) -> __m256i {
    let high: __m256i = _mm256_and_si256(_mm256_srli_epi16::<4>(chars), _mm256_set1_epi8(0x0F));
    let shifts: __m256i = _mm256_shuffle_epi8(decoding.shifts, high);
    let values: __m256i = _mm256_and_si256(_mm256_add_epi8(chars, shifts), _mm256_set1_epi8(0x3F));
    let values: __m256i = select(
        _mm256_cmpeq_epi8(chars, decoding.c63),
        _mm256_set1_epi8(62),
        values,
    );
    select(
        _mm256_cmpeq_epi8(chars, decoding.c64),
        _mm256_set1_epi8(63),
        values,
    )
}

/// Selects the bytes of `a` where the `mask` is set and the bytes of `b` elsewhere.
#[inline]
#[target_feature(enable = "avx2")]
fn select(mask: __m256i, a: __m256i, b: __m256i) -> __m256i {
    _mm256_or_si256(_mm256_and_si256(mask, a), _mm256_andnot_si256(mask, b))
}

/// Packs the 4 6-bit `values` of each 32-bit lane into 3 bytes, in the first 24 bytes.
#[inline]
#[target_feature(enable = "avx2")]
fn pack_values(values: __m256i) -> __m256i {
    // The values are below 64, so the multiplies and adds pack the bits without carries.
    let pairs: __m256i = _mm256_maddubs_epi16(values, _mm256_set1_epi32(0x0140_0140));
    let groups: __m256i = _mm256_madd_epi16(pairs, _mm256_set1_epi32(0x0001_1000));
    let shuffle: __m256i = _mm256_broadcastsi128_si256(ssse3::pack_shuffle());
    // Each half packs its 12 bytes at its start.
    // So the 3 32-bit lanes of the high half move next to the low half.
    let bytes: __m256i = _mm256_shuffle_epi8(groups, shuffle);
    _mm256_permutevar8x32_epi32(bytes, _mm256_setr_epi32(0, 1, 2, 4, 5, 6, 3, 7))
}
