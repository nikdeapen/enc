use crate::base_64::Base64;
use crate::data::base_64::decode::SHIFTS;
use crate::data::base_64::simd::{HIGH_NIBBLE_BITS, low_nibble_bits};
use crate::data::util::has_ssse3;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8, _mm_cmpgt_epi8,
    _mm_cvtsi128_si32, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16, _mm_movemask_epi8,
    _mm_mulhi_epu16, _mm_mullo_epi16, _mm_or_si128, _mm_set1_epi8, _mm_set1_epi32, _mm_setr_epi8,
    _mm_setzero_si128, _mm_shuffle_epi8, _mm_srli_epi16, _mm_srli_si128, _mm_storel_epi64,
    _mm_storeu_si128, _mm_subs_epu8,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8, _mm_cmpgt_epi8,
    _mm_cvtsi128_si32, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16, _mm_movemask_epi8,
    _mm_mulhi_epu16, _mm_mullo_epi16, _mm_or_si128, _mm_set1_epi8, _mm_set1_epi32, _mm_setr_epi8,
    _mm_setzero_si128, _mm_shuffle_epi8, _mm_srli_epi16, _mm_srli_si128, _mm_storel_epi64,
    _mm_storeu_si128, _mm_subs_epu8,
};
use core::mem::MaybeUninit;

/// Encodes the `data` into the `target` with the `base_64` config, without padding.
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
    if data.len() >= 16 && has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { encode_blocks_ssse3(base_64, data, target) }
    } else {
        0
    }
}

/// The `encode_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn encode_blocks_ssse3(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let offsets: __m128i = char_offsets(base_64);
    let shuffle: __m128i = group_shuffle();
    let mut encoded: usize = 0;
    // Each 16-byte load holds a 12-byte block & 4 bytes past it, so the loop stops once fewer than 16 bytes are left.
    for (block, target) in data
        .windows(16)
        .step_by(12)
        .zip(target.as_chunks_mut::<16>().0)
    {
        // SAFETY: The `block` is 16 bytes, and the load is unaligned.
        let bytes: __m128i = unsafe { _mm_loadu_si128(block.as_ptr().cast::<__m128i>()) };
        let chars: __m128i = encode_chars(encode_indices(bytes, shuffle), offsets);
        // SAFETY: The `target` is 16 bytes, and the store is unaligned.
        unsafe { _mm_storeu_si128(target.as_mut_ptr().cast::<__m128i>(), chars) };
        encoded += 12;
    }
    encode_rest(offsets, data, encoded, target)
}

/// Encodes the full groups of the `data` after the `encoded` bytes, 4 groups at a time.
///
/// Returns the number of `data` bytes encoded in all.
///
/// # Note
/// - The `data` must have at least 16 bytes, so the last 4 groups can be encoded again with the earlier groups.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_rest(
    offsets: __m128i,
    data: &[u8],
    encoded: usize,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let end: usize = data.len() / 3 * 3;
    let mut start: usize = encoded;
    while start + 12 <= end {
        encode_groups(offsets, data, start, &mut target[start / 3 * 4..]);
        start += 12;
    }
    if start < end {
        // The last groups are encoded with the groups before them, which are encoded again as the same chars.
        encode_groups(offsets, data, end - 12, &mut target[(end - 12) / 3 * 4..]);
    }
    end
}

/// Encodes the 4 groups at the `start` of the `data` into the first 16 bytes of the `target`.
///
/// # Note
/// - The `data` must have at least 16 bytes, since the groups are loaded as 16 bytes.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_groups(offsets: __m128i, data: &[u8], start: usize, target: &mut [MaybeUninit<u8>]) {
    // The load starts earlier near the end of the `data`, & the shuffle skips the extra bytes.
    let load: usize = start.min(data.len() - 16);
    let skip: __m128i = _mm_set1_epi8((start - load) as i8);
    // SAFETY: The load is 16 bytes from at most 16 bytes before the end of the `data`, and it's unaligned.
    let bytes: __m128i = unsafe { _mm_loadu_si128(data[load..].as_ptr().cast::<__m128i>()) };
    let shuffle: __m128i = _mm_add_epi8(group_shuffle(), skip);
    let chars: __m128i = encode_chars(encode_indices(bytes, shuffle), offsets);
    // SAFETY: The `target` has at least 16 bytes, which the 4 groups are encoded as, and the store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), chars) };
}

/// Gets the shuffle of each 12 bytes into a 32-bit lane per group, as the bytes `[b, a, c, b]` of the group `[a, b, c]`.
#[inline]
#[target_feature(enable = "ssse3")]
fn group_shuffle() -> __m128i {
    _mm_setr_epi8(1, 0, 2, 1, 4, 3, 5, 4, 7, 6, 8, 7, 10, 9, 11, 10)
}

/// Gets the offsets from each char index to its char, by the index group from `encode_chars`.
#[inline]
#[target_feature(enable = "ssse3")]
fn char_offsets(base_64: &Base64) -> __m128i {
    let digit: i8 = b'0'.wrapping_sub(52) as i8;
    _mm_setr_epi8(
        (b'a' - 26) as i8,
        digit,
        digit,
        digit,
        digit,
        digit,
        digit,
        digit,
        digit,
        digit,
        digit,
        base_64.v63().wrapping_sub(62) as i8,
        base_64.v64().wrapping_sub(63) as i8,
        b'A' as i8,
        0,
        0,
    )
}

/// Splits the 4 groups the `shuffle` picks from the `bytes` into the 16 6-bit char indices.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_indices(bytes: __m128i, shuffle: __m128i) -> __m128i {
    // Each 32-bit lane gets the bytes `[b, a, c, b]` of its group, so the multiplies can shift each index into place.
    let bytes: __m128i = _mm_shuffle_epi8(bytes, shuffle);
    let high: __m128i = _mm_and_si128(bytes, _mm_set1_epi32(0x0FC0_FC00));
    let high: __m128i = _mm_mulhi_epu16(high, _mm_set1_epi32(0x0400_0040));
    let low: __m128i = _mm_and_si128(bytes, _mm_set1_epi32(0x003F_03F0));
    let low: __m128i = _mm_mullo_epi16(low, _mm_set1_epi32(0x0100_0010));
    _mm_or_si128(high, low)
}

/// Encodes the 16 char `indices` as chars with the `offsets`.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_chars(indices: __m128i, offsets: __m128i) -> __m128i {
    // The groups: 0 for `a-z`, 1 to 10 for `0-9`, 11 & 12 for the 63rd & 64th chars, & 13 for `A-Z`.
    let groups: __m128i = _mm_subs_epu8(indices, _mm_set1_epi8(51));
    let upper: __m128i = _mm_cmpgt_epi8(_mm_set1_epi8(26), indices);
    let groups: __m128i = _mm_or_si128(groups, _mm_and_si128(upper, _mm_set1_epi8(13)));
    _mm_add_epi8(indices, _mm_shuffle_epi8(offsets, groups))
}

/// The constants to decode chars with a config.
#[derive(Copy, Clone)]
struct Decoding {
    shifts: __m128i,
    v63: __m128i,
    v64: __m128i,
}

/// Decodes the unpadded `data` into the `target` with the `base_64` config.
///
/// Returns the number of `data` bytes decoded.
///
/// # Note
/// - The `target` length must be exactly the decoded length.
/// - Each char is decoded like `Base64::decode_char` decodes it, so invalid data decodes the same as the scalar decoding.
#[inline]
pub(crate) fn decode_blocks(
    base_64: &Base64,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() >= 16 && has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { decode_blocks_ssse3(base_64, data, target) }
    } else {
        0
    }
}

/// The `decode_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn decode_blocks_ssse3(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let decoding: Decoding = Decoding {
        // SAFETY: The `SHIFTS` are 16 bytes, and the load is unaligned.
        shifts: unsafe { _mm_loadu_si128(SHIFTS.as_ptr().cast::<__m128i>()) },
        v63: _mm_set1_epi8(base_64.v63() as i8),
        v64: _mm_set1_epi8(base_64.v64() as i8),
    };
    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    // Each block is stored as 16 bytes, so the last block is left for the 12-byte stores.
    let count: usize = blocks.len().min(target.len().saturating_sub(4) / 12);
    for (i, block) in blocks[..count].iter().enumerate() {
        // SAFETY: The `block` is 16 bytes, and the load is unaligned.
        let chars: __m128i = unsafe { _mm_loadu_si128(block.as_ptr().cast::<__m128i>()) };
        // SAFETY: The store ends at `i * 12 + 16`, which is at most `count * 12 + 4`, so it's in the `target`.
        let target: *mut __m128i = unsafe { target.as_mut_ptr().add(i * 12).cast::<__m128i>() };
        // SAFETY: The `target` has 16 bytes, and the store is unaligned.
        unsafe { _mm_storeu_si128(target, pack_values(decode_chars(decoding, chars))) };
    }
    decode_rest(decoding, data, count * 16, target)
}

/// Decodes the full groups of the `data` after the `decoded` chars, 4 groups at a time.
///
/// Returns the number of `data` bytes decoded in all.
///
/// # Note
/// - The `data` must have at least 16 bytes, so the last 4 groups can be decoded again with the earlier groups.
#[inline]
#[target_feature(enable = "ssse3")]
fn decode_rest(
    decoding: Decoding,
    data: &[u8],
    decoded: usize,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let end: usize = data.len() / 4 * 4;
    let mut start: usize = decoded;
    while start + 16 <= end {
        decode_groups(decoding, &data[start..], &mut target[start / 4 * 3..]);
        start += 16;
    }
    if start < end {
        // The last groups are decoded with the groups before them, which are decoded again as the same bytes.
        decode_groups(
            decoding,
            &data[end - 16..],
            &mut target[(end - 16) / 4 * 3..],
        );
    }
    end
}

/// Decodes the first 4 groups of the `chars` into the first 12 bytes of the `target`.
#[inline]
#[target_feature(enable = "ssse3")]
fn decode_groups(decoding: Decoding, chars: &[u8], target: &mut [MaybeUninit<u8>]) {
    // SAFETY: The `chars` have at least 16 bytes, and the load is unaligned.
    let chars: __m128i = unsafe { _mm_loadu_si128(chars[..16].as_ptr().cast::<__m128i>()) };
    let bytes: __m128i = pack_values(decode_chars(decoding, chars));
    let target: &mut [MaybeUninit<u8>] = &mut target[..12];
    // SAFETY: The `target` has 12 bytes: the 8-byte store & the unaligned 4-byte write after it.
    unsafe {
        _mm_storel_epi64(target.as_mut_ptr().cast::<__m128i>(), bytes);
        let last: i32 = _mm_cvtsi128_si32(_mm_srli_si128::<8>(bytes));
        target
            .as_mut_ptr()
            .add(8)
            .cast::<i32>()
            .write_unaligned(last);
    }
}

/// Decodes the 16 `chars` as 6-bit values.
#[inline]
#[target_feature(enable = "ssse3")]
fn decode_chars(decoding: Decoding, chars: __m128i) -> __m128i {
    let high: __m128i = _mm_and_si128(_mm_srli_epi16::<4>(chars), _mm_set1_epi8(0x0F));
    let shifts: __m128i = _mm_shuffle_epi8(decoding.shifts, high);
    let values: __m128i = _mm_and_si128(_mm_add_epi8(chars, shifts), _mm_set1_epi8(0x3F));
    let values: __m128i = select(
        _mm_cmpeq_epi8(chars, decoding.v63),
        _mm_set1_epi8(62),
        values,
    );
    select(
        _mm_cmpeq_epi8(chars, decoding.v64),
        _mm_set1_epi8(63),
        values,
    )
}

/// Selects the bytes of `a` where the `mask` is set & the bytes of `b` elsewhere.
#[inline]
#[target_feature(enable = "ssse3")]
fn select(mask: __m128i, a: __m128i, b: __m128i) -> __m128i {
    _mm_or_si128(_mm_and_si128(mask, a), _mm_andnot_si128(mask, b))
}

/// Packs the 4 6-bit `values` of each 32-bit lane into 3 bytes, in the first 12 bytes.
#[inline]
#[target_feature(enable = "ssse3")]
fn pack_values(values: __m128i) -> __m128i {
    // The values are below 64, so the multiplies & adds pack the bits without carries.
    let pairs: __m128i = _mm_maddubs_epi16(values, _mm_set1_epi32(0x0140_0140));
    let groups: __m128i = _mm_madd_epi16(pairs, _mm_set1_epi32(0x0001_1000));
    let shuffle: __m128i = _mm_setr_epi8(2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, -1, -1, -1, -1);
    _mm_shuffle_epi8(groups, shuffle)
}

/// Checks if the full 64-byte blocks of the `data` are chars of the `base_64` config.
///
/// Returns the number of `data` bytes checked, or `None` if a block has an invalid char.
#[inline]
pub(crate) fn validate_blocks(base_64: &Base64, data: &[u8]) -> Option<usize> {
    if data.len() >= 64 && has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { validate_blocks_ssse3(base_64, data) }
    } else {
        Some(0)
    }
}

/// The `validate_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn validate_blocks_ssse3(base_64: &Base64, data: &[u8]) -> Option<usize> {
    let low_bits: [u8; 16] = low_nibble_bits(base_64);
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

/// Checks which of the 16 `chars` are invalid.
#[inline]
#[target_feature(enable = "ssse3")]
fn invalid_chars(low_bits: __m128i, high_bits: __m128i, chars: __m128i) -> __m128i {
    let nibble: __m128i = _mm_set1_epi8(0x0F);
    let low: __m128i = _mm_shuffle_epi8(low_bits, _mm_and_si128(chars, nibble));
    let high: __m128i =
        _mm_shuffle_epi8(high_bits, _mm_and_si128(_mm_srli_epi16::<4>(chars), nibble));
    _mm_cmpeq_epi8(_mm_and_si128(low, high), _mm_setzero_si128())
}
