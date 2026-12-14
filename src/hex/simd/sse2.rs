#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_cmpgt_epi8, _mm_cvtsi32_si128, _mm_cvtsi128_si32,
    _mm_loadl_epi64, _mm_loadu_si128, _mm_or_si128, _mm_packus_epi16, _mm_set1_epi8,
    _mm_set1_epi16, _mm_slli_epi16, _mm_srli_epi16, _mm_storel_epi64, _mm_storeu_si128,
    _mm_unpackhi_epi8, _mm_unpacklo_epi8,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_cmpgt_epi8, _mm_cvtsi32_si128, _mm_cvtsi128_si32,
    _mm_loadl_epi64, _mm_loadu_si128, _mm_or_si128, _mm_packus_epi16, _mm_set1_epi8,
    _mm_set1_epi16, _mm_slli_epi16, _mm_srli_epi16, _mm_storel_epi64, _mm_storeu_si128,
    _mm_unpackhi_epi8, _mm_unpacklo_epi8,
};
use core::mem::MaybeUninit;

/// Encodes the `data` into the `target` with the hex `chars`.
///
/// Returns the number of `data` bytes encoded.
/// It is all of them, or none if there are fewer than 4.
///
/// # Note
/// - The `target` must hold at least twice the `data` length.
/// - The full 16-byte blocks are encoded, and then the last 16 bytes, which overlap them.
/// - Shorter data is encoded as 2 overlapping blocks of 8 or 4 bytes.
/// - So the scalar code encodes at most 3 bytes.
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

    // The letters start right after `9` in a hex table.
    // So this is the gap from `9` to the first letter.
    let gap: __m128i = _mm_set1_epi8((chars[10] - b'9' - 1) as i8);
    let len: usize = data.len();
    match len {
        16.. => encode_full_blocks(gap, data, target),
        8.. => {
            encode_8(gap, data, target);
            if len > 8 {
                encode_8(gap, &data[len - 8..], &mut target[(len - 8) * 2..]);
            }
        }
        4.. => {
            encode_4(gap, data, target);
            if len > 4 {
                encode_4(gap, &data[len - 4..], &mut target[(len - 4) * 2..]);
            }
        }
        _ => return 0,
    }
    len
}

/// Encodes the full 16-byte blocks of the `data` into the `target`, and then the last 16 bytes.
///
/// The `gap` is from `9` to the first letter.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_full_blocks(gap: __m128i, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    let targets: &mut [[MaybeUninit<u8>; 32]] = target.as_chunks_mut::<32>().0;
    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        encode_16(gap, block, target);
    }
    let len: usize = data.len();
    if !len.is_multiple_of(16) {
        encode_16(gap, &data[len - 16..], &mut target[(len - 16) * 2..]);
    }
}

/// Encodes the 16 bytes at the start of the `data` into the 32 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_16(gap: __m128i, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 16 bytes, which the index checks, and the load is unaligned.
    let bytes: __m128i = unsafe { _mm_loadu_si128(data[..16].as_ptr().cast::<__m128i>()) };
    let (high, low): (__m128i, __m128i) = encode_bytes(bytes, gap);
    let target: *mut __m128i = target[..32].as_mut_ptr().cast::<__m128i>();
    // SAFETY: The slice is 32 bytes, which the index checks, and the stores are unaligned.
    unsafe {
        _mm_storeu_si128(target, _mm_unpacklo_epi8(high, low));
        _mm_storeu_si128(target.add(1), _mm_unpackhi_epi8(high, low));
    }
}

/// Encodes the 8 bytes at the start of the `data` into the 16 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_8(gap: __m128i, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 8 bytes, which the index checks, and the load is unaligned.
    let bytes: __m128i = unsafe { _mm_loadl_epi64(data[..8].as_ptr().cast::<__m128i>()) };
    let (high, low): (__m128i, __m128i) = encode_bytes(bytes, gap);
    let target: *mut __m128i = target[..16].as_mut_ptr().cast::<__m128i>();
    // SAFETY: The slice is 16 bytes, which the index checks, and the store is unaligned.
    unsafe { _mm_storeu_si128(target, _mm_unpacklo_epi8(high, low)) };
}

/// Encodes the 4 bytes at the start of the `data` into the 8 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_4(gap: __m128i, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let mut word: [u8; 4] = [0; 4];
    word.copy_from_slice(&data[..4]);
    let bytes: __m128i = _mm_cvtsi32_si128(i32::from_le_bytes(word));
    let (high, low): (__m128i, __m128i) = encode_bytes(bytes, gap);
    let target: *mut __m128i = target[..8].as_mut_ptr().cast::<__m128i>();
    // SAFETY: The slice is 8 bytes, which the index checks, and the store is unaligned.
    unsafe { _mm_storel_epi64(target, _mm_unpacklo_epi8(high, low)) };
}

/// Encodes the high and the low nibbles of the `bytes` as hex chars.
///
/// The `gap` is from `9` to the first letter.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_bytes(bytes: __m128i, gap: __m128i) -> (__m128i, __m128i) {
    let mask: __m128i = _mm_set1_epi8(0x0F);
    let high: __m128i = encode_nibbles(_mm_and_si128(_mm_srli_epi16::<4>(bytes), mask), gap);
    (high, encode_nibbles(_mm_and_si128(bytes, mask), gap))
}

/// Encodes each of the `nibbles` as a hex char with the `gap` from `9` to the first letter.
#[inline]
#[target_feature(enable = "sse2")]
fn encode_nibbles(nibbles: __m128i, gap: __m128i) -> __m128i {
    let letters: __m128i = _mm_and_si128(_mm_cmpgt_epi8(nibbles, _mm_set1_epi8(9)), gap);
    _mm_add_epi8(_mm_add_epi8(nibbles, _mm_set1_epi8(b'0' as i8)), letters)
}

/// Decodes the `data` into the `target`.
///
/// Returns the number of `data` bytes decoded.
/// It is all of them, or none if there are fewer than 8.
///
/// # Note
/// - The `data` length must be even.
/// - The `target` must hold at least half of it.
/// - Each char is decoded like `Hex::decode_byte` decodes it.
/// - So invalid data decodes the same as the scalar decoding.
/// - The full 32-char blocks are decoded, and then the last 32 chars, which overlap them.
/// - Shorter data is decoded as 2 overlapping blocks of 16 or 8 chars.
/// - So the scalar code decodes at most 6 chars.
#[inline]
pub(crate) fn decode_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: SSE2 is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { decode_blocks_sse2(data, target) }
}

/// The `decode_blocks` implementation, which needs SSE2 to call the intrinsics.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_blocks_sse2(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    debug_assert!(data.len().is_multiple_of(2) && target.len() * 2 >= data.len());

    let len: usize = data.len();
    match len {
        32.. => decode_full_blocks(data, target),
        16.. => {
            decode_16(data, target);
            if len > 16 {
                decode_16(&data[len - 16..], &mut target[(len - 16) / 2..]);
            }
        }
        8.. => {
            decode_8(data, target);
            if len > 8 {
                decode_8(&data[len - 8..], &mut target[(len - 8) / 2..]);
            }
        }
        _ => return 0,
    }
    len
}

/// Decodes the full 32-char blocks of the `data` into the `target`, and then the last 32 chars.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_full_blocks(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    let targets: &mut [[MaybeUninit<u8>; 16]] = target.as_chunks_mut::<16>().0;
    for (block, target) in blocks.iter().zip(targets.iter_mut()) {
        decode_32(block, target);
    }
    let len: usize = data.len();
    if !len.is_multiple_of(32) {
        decode_32(&data[len - 32..], &mut target[(len - 32) / 2..]);
    }
}

/// Decodes the 32 chars at the start of the `data` into the 16 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_32(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let chars: *const __m128i = data[..32].as_ptr().cast::<__m128i>();
    // SAFETY: The slice is 32 bytes, which the index checks, and the loads are unaligned.
    let (first, second): (__m128i, __m128i) =
        unsafe { (_mm_loadu_si128(chars), _mm_loadu_si128(chars.add(1))) };
    let bytes: __m128i = _mm_packus_epi16(decode_pairs(first), decode_pairs(second));
    // SAFETY: The slice is 16 bytes, which the index checks, and the store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Decodes the 16 chars at the start of the `data` into the 8 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_16(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 16 bytes, which the index checks, and the load is unaligned.
    let chars: __m128i = unsafe { _mm_loadu_si128(data[..16].as_ptr().cast::<__m128i>()) };
    let pairs: __m128i = decode_pairs(chars);
    let bytes: __m128i = _mm_packus_epi16(pairs, pairs);
    // SAFETY: The slice is 8 bytes, which the index checks, and the store is unaligned.
    unsafe { _mm_storel_epi64(target[..8].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Decodes the 8 chars at the start of the `data` into the 4 bytes at the start of the `target`.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_8(data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The slice is 8 bytes, which the index checks, and the load is unaligned.
    let chars: __m128i = unsafe { _mm_loadl_epi64(data[..8].as_ptr().cast::<__m128i>()) };
    let pairs: __m128i = decode_pairs(chars);
    let bytes: [u8; 4] = _mm_cvtsi128_si32(_mm_packus_epi16(pairs, pairs)).to_le_bytes();
    for (target, b) in target[..4].iter_mut().zip(bytes) {
        target.write(b);
    }
}

/// Decodes the 8 char pairs of the `chars` into the low byte of each 16-bit lane.
#[inline]
#[target_feature(enable = "sse2")]
fn decode_pairs(chars: __m128i) -> __m128i {
    // Each char decodes as `(c & 0x0F) + 9 * (c >> 6)`.
    // The `c >> 6` is at most `3`, so `9 * x` is `(x << 3) + x`.
    let low_bits: __m128i = _mm_and_si128(chars, _mm_set1_epi8(0x0F));
    let top_bits: __m128i = _mm_and_si128(_mm_srli_epi16::<6>(chars), _mm_set1_epi8(0x03));
    let nines: __m128i = _mm_add_epi8(_mm_slli_epi16::<3>(top_bits), top_bits);
    let nibbles: __m128i = _mm_add_epi8(low_bits, nines);

    // Each lane holds the high nibble in its low byte and the low nibble in its high byte.
    let high: __m128i = _mm_slli_epi16::<4>(_mm_and_si128(nibbles, _mm_set1_epi16(0x00FF)));
    let low: __m128i = _mm_srli_epi16::<8>(nibbles);
    // The mask drops the bits a `u8` shift would drop, so the pack never saturates.
    _mm_and_si128(_mm_or_si128(high, low), _mm_set1_epi16(0x00FF))
}
