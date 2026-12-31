use crate::base_85::variant::INVALID;
use crate::util::has_ssse3;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_add_epi32, _mm_adds_epu8, _mm_and_si128, _mm_andnot_si128,
    _mm_castsi128_ps, _mm_cmpeq_epi32, _mm_cmpgt_epi8, _mm_cmpgt_epi32, _mm_cvtepi32_ps,
    _mm_cvtsi128_si32, _mm_cvttps_epi32, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16,
    _mm_min_epu8, _mm_movemask_epi8, _mm_mul_epu32, _mm_mul_ps, _mm_mulhi_epu16, _mm_mullo_epi16,
    _mm_or_si128, _mm_packs_epi32, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32,
    _mm_set1_epi64x, _mm_setzero_si128, _mm_shuffle_epi8, _mm_slli_epi16, _mm_slli_epi32,
    _mm_slli_epi64, _mm_srli_epi16, _mm_srli_epi64, _mm_storeu_si128, _mm_sub_epi8, _mm_sub_epi16,
    _mm_xor_si128,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_add_epi32, _mm_adds_epu8, _mm_and_si128, _mm_andnot_si128,
    _mm_castsi128_ps, _mm_cmpeq_epi32, _mm_cmpgt_epi8, _mm_cmpgt_epi32, _mm_cvtepi32_ps,
    _mm_cvtsi128_si32, _mm_cvttps_epi32, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16,
    _mm_min_epu8, _mm_movemask_epi8, _mm_mul_epu32, _mm_mul_ps, _mm_mulhi_epu16, _mm_mullo_epi16,
    _mm_or_si128, _mm_packs_epi32, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32,
    _mm_set1_epi64x, _mm_setzero_si128, _mm_shuffle_epi8, _mm_slli_epi16, _mm_slli_epi32,
    _mm_slli_epi64, _mm_srli_epi16, _mm_srli_epi64, _mm_storeu_si128, _mm_sub_epi8, _mm_sub_epi16,
    _mm_xor_si128,
};
use core::mem::MaybeUninit;

/// The data length [encode_blocks] and [encode_nonzero_blocks] need to encode any of it.
pub(crate) const MIN_BLOCKS_LEN: usize = 16;

/// The data length the decoders and validators of groups need to decode or check any of it.
pub(crate) const MIN_GROUPS_LEN: usize = 20;

/// An index that is out of the range of a shuffle. Its byte is `0`.
const NONE: u8 = 0x80;

/// The shuffle of each 4 bytes into a 32-bit lane in the other order.
static SWAP_BYTES: [u8; 16] = [3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12];

/// The shuffles of the chars of 4 quads and of the 1st chars of their 16 blocks into the 80 chars.
///
/// # Note
/// - They shuffle 16 chars at a time.
/// - The 3 shuffles of the 16 chars `k` are for the quad `k - 1`, the quad `k` and the 1st chars.
/// - The first 16 chars have the quad `0` in place of the quad `k - 1`.
static CHAR_SHUFFLES: [[[u8; 16]; 3]; 5] = char_shuffles();

/// The shuffles of the chars of 1 quad and the 1st chars of its 4 blocks into the first 16 chars.
///
/// # Note
/// - The last shuffles the quad into the last 4 chars.
static QUAD_CHAR_SHUFFLES: [[u8; 16]; 3] = quad_char_shuffles();

/// The shuffles of 80 digits into the 2nd to 5th digits and the 1st digits of 4 quads.
///
/// # Note
/// - The 1st digits are in 32-bit lanes.
/// - Each quad comes from the 16 digits it starts in and the next 16. There is a shuffle for each.
/// - The first 2 shuffles of a quad give its 2nd to 5th digits. The last 2 give its 1st digits.
static DIGIT_SHUFFLES: [[[u8; 16]; 4]; 4] = digit_shuffles();

/// The shuffles of 20 digits into their quad.
///
/// # Note
/// - The digits are loaded as the first 16 and the last 16.
/// - The first 2 give the 2nd to 5th digits. The last gives the 1st digits in 32-bit lanes.
static QUAD_DIGIT_SHUFFLES: [[u8; 16]; 3] = quad_digit_shuffles();

/// The bits of the f32 just above `1 / 85^2`.
///
/// # Note
/// - Its product with a value below `2^20` truncates to the quotient of the value by `85^2`.
const INVERSE_7225: i32 = 0x3911_21B3;

/// The 85 chars of a variant in registers.
///
/// # Note
/// - They are the last 23 chars and the offsets of the runs of 10, 26 and 26 chars before them.
#[must_use]
#[derive(Copy, Clone)]
struct Chars {
    first: __m128i,
    second: __m128i,
    third: __m128i,
    last_low: __m128i,
    last_high: __m128i,
}

/// The values of the chars from 32 to 127 in registers, 16 at a time.
///
/// # Note
/// - Each 16 are XORed with the 16 before.
/// - The chars below 32 are `INVALID` in every variant. So the registers don't have their values.
#[must_use]
#[derive(Copy, Clone)]
struct Values {
    deltas: [__m128i; 6],
}

/// Encodes the start of the data and gets how many bytes it encoded.
///
/// # Note
/// - It encodes a multiple of 16 bytes.
/// - The `target` has room for 5 chars per block.
#[inline]
pub(crate) fn encode_blocks(
    chars: &[u8; 85],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_BLOCKS_LEN || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { encode_blocks_ssse3(chars, data, target, false) }
}

/// Encodes the start of the data up to a block of zeros and gets how many bytes it encoded.
///
/// # Note
/// - It encodes a multiple of 16 bytes as 5 chars per block.
/// - It stops at the first 4 blocks with a block of zeros.
/// - Ascii85 encodes a block of zeros as `z`. So its blocks are encoded here up to one.
/// - The blocks are only encoded while the `target` has room for them.
#[inline]
pub(crate) fn encode_nonzero_blocks(
    chars: &[u8; 85],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_BLOCKS_LEN || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { encode_blocks_ssse3(chars, data, target, true) }
}

/// The SSSE3 implementation of [encode_blocks] and [encode_nonzero_blocks].
///
/// # Note
/// - It stops at a block of zeros if `nonzero`.
/// - The `nonzero` isn't a const. So the 2 uses share the one caller of [encode_16].
/// - With one caller, LLVM inlines [encode_16].
#[inline(never)]
#[target_feature(enable = "ssse3")]
fn encode_blocks_ssse3(
    chars: &[u8; 85],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
    nonzero: bool,
) -> usize {
    let chars: Chars = load_chars(chars);
    let mut encoded: usize = 0;
    for (block, target) in data
        .as_chunks::<64>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<80>().0)
    {
        let quads: [__m128i; 4] = core::array::from_fn(|i: usize| load(&block[i * 16..]));
        if nonzero {
            let zeros: __m128i = quads
                .iter()
                .fold(_mm_setzero_si128(), |all: __m128i, quad: &__m128i| {
                    _mm_or_si128(all, zero_blocks(*quad))
                });
            if _mm_movemask_epi8(zeros) != 0 {
                break;
            }
        }
        encode_16(chars, quads, target);
        encoded += 64;
    }
    for (quad, target) in data[encoded..]
        .as_chunks::<16>()
        .0
        .iter()
        .zip(target[encoded / 4 * 5..].as_chunks_mut::<20>().0)
    {
        let bytes: __m128i = load(quad);
        if nonzero && _mm_movemask_epi8(zero_blocks(bytes)) != 0 {
            return encoded;
        }
        encode_4(chars, bytes, target);
        encoded += 16;
    }
    encoded
}

/// Loads the first 16 bytes of a slice.
#[inline]
#[target_feature(enable = "ssse3")]
fn load(bytes: &[u8]) -> __m128i {
    // SAFETY: The slice checks that there are 16 `bytes`. The load is unaligned.
    unsafe { _mm_loadu_si128(bytes[..16].as_ptr().cast::<__m128i>()) }
}

/// Loads the 16 bytes of a table.
#[inline]
#[target_feature(enable = "ssse3")]
fn load_table(table: &[u8; 16]) -> __m128i {
    load(table)
}

/// Stores the bytes into the first 16 bytes of the target.
#[inline]
#[target_feature(enable = "ssse3")]
fn store(target: &mut [MaybeUninit<u8>], bytes: __m128i) {
    // SAFETY: The slice checks that the `target` has 16 bytes. The store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Gets a mask of the 4 blocks that are zero.
#[inline]
#[target_feature(enable = "ssse3")]
fn zero_blocks(bytes: __m128i) -> __m128i {
    _mm_cmpeq_epi32(bytes, _mm_setzero_si128())
}

/// Loads the 85 chars into registers.
///
/// # Note
/// - The first 62 chars of every variant are runs of 10, 26 and 26 chars in a row.
/// - The runs of Z85 are `0-9`, `a-z` and `A-Z`.
#[inline]
#[target_feature(enable = "ssse3")]
fn load_chars(chars: &[u8; 85]) -> Chars {
    let mut last_high: [u8; 16] = [0; 16];
    last_high[..7].copy_from_slice(&chars[78..]);
    Chars {
        first: _mm_set1_epi8(chars[0] as i8),
        second: _mm_set1_epi8(chars[10].wrapping_sub(chars[9]).wrapping_sub(1) as i8),
        third: _mm_set1_epi8(chars[36].wrapping_sub(chars[35]).wrapping_sub(1) as i8),
        last_low: load(&chars[62..]),
        last_high: load_table(&last_high),
    }
}

/// Maps digits to their chars.
///
/// # Note
/// - The `digits` must be less than 85.
#[inline]
#[target_feature(enable = "ssse3")]
fn to_chars(chars: Chars, digits: __m128i) -> __m128i {
    // The first 62 chars are 3 runs. So each digit is offset by the runs up to its own.
    let mut run: __m128i = _mm_add_epi8(digits, chars.first);
    let second: __m128i = _mm_cmpgt_epi8(digits, _mm_set1_epi8(9));
    run = _mm_add_epi8(run, _mm_and_si128(second, chars.second));
    let third: __m128i = _mm_cmpgt_epi8(digits, _mm_set1_epi8(35));
    run = _mm_add_epi8(run, _mm_and_si128(third, chars.third));

    // The last 23 chars are looked up.
    // A digit out of the range of a table has the top bit after the saturating add.
    let low: __m128i = _mm_adds_epu8(_mm_sub_epi8(digits, _mm_set1_epi8(62)), _mm_set1_epi8(0x70));
    let high: __m128i = _mm_adds_epu8(_mm_sub_epi8(digits, _mm_set1_epi8(78)), _mm_set1_epi8(0x70));
    let last: __m128i = _mm_or_si128(
        _mm_shuffle_epi8(chars.last_low, low),
        _mm_shuffle_epi8(chars.last_high, high),
    );
    let is_last: __m128i = _mm_cmpgt_epi8(digits, _mm_set1_epi8(61));
    _mm_or_si128(_mm_andnot_si128(is_last, run), last)
}

/// Splits 4 big-endian blocks into their 2nd to 5th digits and their 1st digits.
///
/// # Note
/// - The 2nd to 5th digits are in order. The 1st digits are in 32-bit lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn block_digits(bytes: __m128i) -> (__m128i, __m128i) {
    let value: __m128i = _mm_shuffle_epi8(bytes, load_table(&SWAP_BYTES));

    // The value splits into its top 3 digits and its bottom 2 at `85^2`.
    // This is an exact multiply by `2^44 / 85^2`.
    let magic: __m128i = _mm_set1_epi32(2_434_904_643_u32 as i32);
    let even: __m128i = _mm_srli_epi64::<44>(_mm_mul_epu32(value, magic));
    let odd: __m128i = _mm_srli_epi64::<44>(_mm_mul_epu32(_mm_srli_epi64::<32>(value), magic));
    let top: __m128i = _mm_or_si128(even, _mm_slli_epi64::<32>(odd));

    // The bottom and the middle are less than `2^16`. So their low 16 bits are exact.
    let factor: __m128i = _mm_set1_epi32(7225);
    let bottom: __m128i = _mm_sub_epi16(value, _mm_mullo_epi16(top, factor));
    let inverse: __m128i = _mm_set1_epi32(INVERSE_7225);
    let first: __m128i =
        _mm_cvttps_epi32(_mm_mul_ps(_mm_cvtepi32_ps(top), _mm_castsi128_ps(inverse)));
    let middle: __m128i = _mm_sub_epi16(top, _mm_mullo_epi16(first, factor));

    // The middle and the bottom split into 2 digits each in 16 bits.
    // They pair as the bytes of each block.
    let pairs: __m128i = _mm_or_si128(
        _mm_and_si128(middle, _mm_set1_epi32(0xFFFF)),
        _mm_slli_epi32::<16>(bottom),
    );
    let high: __m128i = _mm_srli_epi16::<4>(_mm_mulhi_epu16(pairs, _mm_set1_epi16(12_337)));
    let low: __m128i = _mm_sub_epi16(pairs, _mm_mullo_epi16(high, _mm_set1_epi16(85)));
    (_mm_or_si128(high, _mm_slli_epi16::<8>(low)), first)
}

/// Encodes the 16 blocks of 4 quads.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_16(chars: Chars, quads: [__m128i; 4], target: &mut [MaybeUninit<u8>; 80]) {
    let digits: [(__m128i, __m128i); 4] = quads.map(|quad: __m128i| block_digits(quad));
    let first: __m128i = _mm_packus_epi16(
        _mm_packs_epi32(digits[0].1, digits[1].1),
        _mm_packs_epi32(digits[2].1, digits[3].1),
    );
    let first: __m128i = to_chars(chars, first);
    let quads: [__m128i; 4] = digits.map(|(digits, _): (__m128i, __m128i)| to_chars(chars, digits));
    for (k, target) in target.as_chunks_mut::<16>().0.iter_mut().enumerate() {
        let [before, after, firsts]: &[[u8; 16]; 3] = &CHAR_SHUFFLES[k];
        let mut chars: __m128i = _mm_or_si128(
            _mm_shuffle_epi8(quads[k.saturating_sub(1)], load_table(before)),
            _mm_shuffle_epi8(first, load_table(firsts)),
        );
        if (1..4).contains(&k) {
            chars = _mm_or_si128(chars, _mm_shuffle_epi8(quads[k], load_table(after)));
        }
        store(target, chars);
    }
}

/// Encodes 4 blocks.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_4(chars: Chars, bytes: __m128i, target: &mut [MaybeUninit<u8>; 20]) {
    let (digits, first): (__m128i, __m128i) = block_digits(bytes);
    let first: __m128i = to_chars(
        chars,
        _mm_packus_epi16(_mm_packs_epi32(first, first), _mm_setzero_si128()),
    );
    let digits: __m128i = to_chars(chars, digits);
    let [quad, firsts, last]: &[[u8; 16]; 3] = &QUAD_CHAR_SHUFFLES;
    store(
        target,
        _mm_or_si128(
            _mm_shuffle_epi8(digits, load_table(quad)),
            _mm_shuffle_epi8(first, load_table(firsts)),
        ),
    );
    let last: u32 = _mm_cvtsi128_si32(_mm_shuffle_epi8(digits, load_table(last))) as u32;
    for (target, c) in target[16..].iter_mut().zip(last.to_le_bytes()) {
        target.write(c);
    }
}

/// Decodes the start of the data and gets how many chars it decoded.
///
/// # Note
/// - It decodes a multiple of 20 chars.
/// - The `target` has room for 4 bytes per group.
/// - Invalid data decodes the same as with the scalar decoding. A group above `u32::MAX` wraps.
#[inline]
pub(crate) fn decode_groups(
    values: &[u8; 256],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_GROUPS_LEN || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { decode_groups_ssse3::<false>(values, data, target) }
}

/// Decodes the start of an Ascii85 body and gets how many chars it decoded.
///
/// # Note
/// - It decodes a multiple of 20 chars.
/// - It stops at the first 4 groups with a char that isn't a digit.
/// - The `values` are the Ascii85 values. They are the chars minus `!`.
/// - The groups are only decoded while the `target` has room for them.
/// - A group above `u32::MAX` wraps.
#[inline]
pub(crate) fn decode_digit_groups(
    values: &[u8; 256],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < MIN_GROUPS_LEN || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { decode_groups_ssse3::<true>(values, data, target) }
}

/// The SSSE3 implementation of [decode_groups] and [decode_digit_groups].
///
/// # Note
/// - With `DIGITS`, it decodes Ascii85 and stops at a char that isn't a digit.
#[inline(never)]
#[target_feature(enable = "ssse3")]
fn decode_groups_ssse3<const DIGITS: bool>(
    values: &[u8; 256],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let values: Values = if DIGITS {
        Values {
            deltas: [_mm_setzero_si128(); 6],
        }
    } else {
        load_values(values)
    };
    let mut decoded: usize = 0;
    for (block, target) in data
        .as_chunks::<80>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<64>().0)
    {
        let (quads, digits): ([(__m128i, __m128i); 4], __m128i) =
            group_digits_16::<DIGITS>(values, block);
        if DIGITS && _mm_movemask_epi8(digits) != 0 {
            break;
        }
        for ((quad, first), target) in quads.iter().zip(target.as_chunks_mut::<16>().0) {
            store_quad(*quad, *first, target);
        }
        decoded += 80;
    }
    for (quad, target) in data[decoded..]
        .as_chunks::<20>()
        .0
        .iter()
        .zip(target[decoded / 5 * 4..].as_chunks_mut::<16>().0)
    {
        let (quad, first, digits): (__m128i, __m128i, __m128i) =
            group_digits_4::<DIGITS>(values, quad);
        if DIGITS && _mm_movemask_epi8(digits) != 0 {
            return decoded;
        }
        store_quad(quad, first, target);
        decoded += 20;
    }
    decoded
}

/// Stores the 4 groups of a quad as big-endian blocks.
///
/// # Note
/// - The `quad` is its 2nd to 5th digits. The `first` is its 1st digits.
#[inline]
#[target_feature(enable = "ssse3")]
fn store_quad(quad: __m128i, first: __m128i, target: &mut [MaybeUninit<u8>; 16]) {
    let value: __m128i = quad_value(quad, first).0;
    store(target, _mm_shuffle_epi8(value, load_table(&SWAP_BYTES)));
}

/// Checks the start of the data and gets how many chars it checked.
///
/// # Note
/// - It checks a multiple of 20 chars.
/// - It's `None` if a group has an invalid char or doesn't fit in 4 bytes.
#[inline]
pub(crate) fn valid_groups(values: &[u8; 256], data: &[u8]) -> Option<usize> {
    if data.len() < MIN_GROUPS_LEN || !has_ssse3() {
        return Some(0);
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { valid_groups_ssse3::<false, false>(values, data) }
}

/// Checks the start of an Ascii85 body and gets how many chars it checked.
///
/// # Note
/// - It checks a multiple of 20 chars.
/// - It stops at the first 4 groups with a char that isn't a digit.
/// - It's `None` if a group before them doesn't fit in 4 bytes.
/// - The `values` are the Ascii85 values. They are the chars minus `!`.
/// - With `CANONICAL`, a zero group is invalid.
#[inline]
pub(crate) fn valid_digit_groups<const CANONICAL: bool>(
    values: &[u8; 256],
    data: &[u8],
) -> Option<usize> {
    if data.len() < MIN_GROUPS_LEN || !has_ssse3() {
        return Some(0);
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { valid_groups_ssse3::<true, CANONICAL>(values, data) }
}

/// The SSSE3 implementation of [valid_groups] and [valid_digit_groups].
///
/// # Note
/// - With `DIGITS`, it checks Ascii85 and stops at a char that isn't a digit.
/// - With `CANONICAL`, a zero group is invalid.
#[inline(never)]
#[target_feature(enable = "ssse3")]
fn valid_groups_ssse3<const DIGITS: bool, const CANONICAL: bool>(
    values: &[u8; 256],
    data: &[u8],
) -> Option<usize> {
    let values: Values = if DIGITS {
        Values {
            deltas: [_mm_setzero_si128(); 6],
        }
    } else {
        load_values(values)
    };
    let mut checked: usize = 0;
    if DIGITS {
        for block in data.as_chunks::<80>().0 {
            let (quads, block_digits): ([(__m128i, __m128i); 4], __m128i) =
                group_digits_16::<true>(values, block);
            if _mm_movemask_epi8(block_digits) != 0 {
                break;
            }
            let block_invalid: __m128i = quads.iter().fold(
                _mm_setzero_si128(),
                |all: __m128i, (quad, first): &(__m128i, __m128i)| {
                    _mm_or_si128(all, quad_invalid::<CANONICAL>(*quad, *first))
                },
            );
            if _mm_movemask_epi8(block_invalid) != 0 {
                return None;
            }
            checked += 80;
        }
        for quad in data[checked..].as_chunks::<20>().0 {
            let (quad, first, quad_digits): (__m128i, __m128i, __m128i) =
                group_digits_4::<true>(values, quad);
            if _mm_movemask_epi8(quad_digits) != 0 {
                return Some(checked);
            }
            if _mm_movemask_epi8(quad_invalid::<CANONICAL>(quad, first)) != 0 {
                return None;
            }
            checked += 20;
        }
        return Some(checked);
    }
    // The value of a char that isn't in the alphabet has the top bit.
    let mut digits: __m128i = _mm_setzero_si128();
    let mut invalid: __m128i = _mm_setzero_si128();
    for chunk in data.as_chunks::<80>().0.chunks(16) {
        for block in chunk {
            let (quads, block_digits): ([(__m128i, __m128i); 4], __m128i) =
                group_digits_16::<false>(values, block);
            let block_invalid: __m128i = quads.iter().fold(
                _mm_setzero_si128(),
                |all: __m128i, (quad, first): &(__m128i, __m128i)| {
                    _mm_or_si128(all, quad_invalid::<CANONICAL>(*quad, *first))
                },
            );
            digits = _mm_or_si128(digits, block_digits);
            invalid = _mm_or_si128(invalid, block_invalid);
        }
        if _mm_movemask_epi8(_mm_or_si128(digits, invalid)) != 0 {
            return None;
        }
        checked += chunk.len() * 80;
    }
    for quad in data[checked..].as_chunks::<20>().0 {
        let (quad, first, quad_digits): (__m128i, __m128i, __m128i) =
            group_digits_4::<false>(values, quad);
        let quad_invalid: __m128i = quad_invalid::<CANONICAL>(quad, first);
        digits = _mm_or_si128(digits, quad_digits);
        invalid = _mm_or_si128(invalid, quad_invalid);
        checked += 20;
    }
    (_mm_movemask_epi8(_mm_or_si128(digits, invalid)) == 0).then_some(checked)
}

/// Loads the values of the chars from 32 to 127 into registers.
#[inline]
#[target_feature(enable = "ssse3")]
fn load_values(values: &[u8; 256]) -> Values {
    let rows: [__m128i; 7] = core::array::from_fn(|i: usize| load(&values[16 + i * 16..]));
    Values {
        deltas: core::array::from_fn(|i: usize| _mm_xor_si128(rows[i + 1], rows[i])),
    }
}

/// Maps chars to their values like the scalar decoding.
///
/// # Note
/// - With `DIGITS`, it maps them to their Ascii85 digits instead.
/// - An Ascii85 char that isn't a digit maps to a byte with the top bit.
#[inline]
#[target_feature(enable = "ssse3")]
fn to_digits<const DIGITS: bool>(values: Values, chars: __m128i) -> __m128i {
    if DIGITS {
        // A digit above 84 is a signed byte above 84 or a negative one.
        // The negative ones have the top bit already.
        let digits: __m128i = _mm_sub_epi8(chars, _mm_set1_epi8(b'!' as i8));
        return _mm_or_si128(digits, _mm_cmpgt_epi8(digits, _mm_set1_epi8(84)));
    }
    // A char above 127 maps like 127. Both are `INVALID` in every variant.
    let chars: __m128i = _mm_min_epu8(chars, _mm_set1_epi8(127));

    // A row after the char's is a negative index. That shuffles to `0`.
    // So the deltas up to its row XOR to its value.
    let mut digits: __m128i = _mm_set1_epi8(INVALID as i8);
    for (i, delta) in values.deltas.iter().enumerate() {
        let index: __m128i = _mm_sub_epi8(chars, _mm_set1_epi8((32 + i * 16) as i8));
        digits = _mm_xor_si128(digits, _mm_shuffle_epi8(*delta, index));
    }
    digits
}

/// Splits 16 groups into the digits of 4 quads and gets all the digits ORed together.
///
/// # Note
/// - Each quad is its 2nd to 5th digits and its 1st digits.
/// - The ORed digits have the top bit if a char is invalid.
#[inline]
#[target_feature(enable = "ssse3")]
fn group_digits_16<const DIGITS: bool>(
    values: Values,
    block: &[u8; 80],
) -> ([(__m128i, __m128i); 4], __m128i) {
    let digits: [__m128i; 5] =
        core::array::from_fn(|i: usize| to_digits::<DIGITS>(values, load(&block[i * 16..])));
    let all: __m128i = digits
        .iter()
        .fold(_mm_setzero_si128(), |all: __m128i, digits: &__m128i| {
            _mm_or_si128(all, *digits)
        });
    let quads: [(__m128i, __m128i); 4] = core::array::from_fn(|quad: usize| {
        // The 20 digits of the quad are in the 16 digits they start in and the next 16.
        let (a, b): (__m128i, __m128i) = (digits[quad * 20 / 16], digits[quad * 20 / 16 + 1]);
        let [quad_a, quad_b, first_a, first_b]: &[[u8; 16]; 4] = &DIGIT_SHUFFLES[quad];
        (
            _mm_or_si128(
                _mm_shuffle_epi8(a, load_table(quad_a)),
                _mm_shuffle_epi8(b, load_table(quad_b)),
            ),
            _mm_or_si128(
                _mm_shuffle_epi8(a, load_table(first_a)),
                _mm_shuffle_epi8(b, load_table(first_b)),
            ),
        )
    });
    (quads, all)
}

/// Splits 4 groups into the digits of a quad and gets all the digits ORed together.
///
/// # Note
/// - The quad is its 2nd to 5th digits and its 1st digits.
/// - The ORed digits have the top bit if a char is invalid.
#[inline]
#[target_feature(enable = "ssse3")]
fn group_digits_4<const DIGITS: bool>(
    values: Values,
    quad: &[u8; 20],
) -> (__m128i, __m128i, __m128i) {
    // The 2 loads overlap. So the second has the last 4 chars at its end.
    let a: __m128i = to_digits::<DIGITS>(values, load(quad));
    let b: __m128i = to_digits::<DIGITS>(values, load(&quad[4..]));
    let [quad_a, quad_b, first]: &[[u8; 16]; 3] = &QUAD_DIGIT_SHUFFLES;
    (
        _mm_or_si128(
            _mm_shuffle_epi8(a, load_table(quad_a)),
            _mm_shuffle_epi8(b, load_table(quad_b)),
        ),
        _mm_shuffle_epi8(a, load_table(first)),
        _mm_or_si128(a, b),
    )
}

/// Gets the values of the 4 groups of a quad and the values of their last 4 digits.
///
/// # Note
/// - The `quad` is the 2nd to 5th digits. The `first` is the 1st digits.
/// - The values of the groups wrap above `u32::MAX`.
#[inline]
#[target_feature(enable = "ssse3")]
fn quad_value(quad: __m128i, first: __m128i) -> (__m128i, __m128i) {
    // Each 2 digits pair as a base-`85^2` digit. Then those pair as the last 4 digits.
    let pairs: __m128i = _mm_maddubs_epi16(quad, _mm_set1_epi16(0x0155));
    let rest: __m128i = _mm_madd_epi16(pairs, _mm_set1_epi32(0x0001_1C39));

    // The 1st digit times `85^4` wraps. The even and odd lanes are multiplied apart.
    let factor: __m128i = _mm_set1_epi32(52_200_625);
    let even: __m128i = _mm_mul_epu32(first, factor);
    let odd: __m128i = _mm_mul_epu32(_mm_srli_epi64::<32>(first), factor);
    let product: __m128i = _mm_or_si128(
        _mm_and_si128(even, _mm_set1_epi64x(u32::MAX as i64)),
        _mm_slli_epi64::<32>(odd),
    );
    (_mm_add_epi32(rest, product), rest)
}

/// Gets a mask of the groups of a quad whose values don't fit in 4 bytes.
///
/// # Note
/// - With `CANONICAL`, the groups that are zero are also in it.
/// - The `quad` is the 2nd to 5th digits. The `first` is the 1st digits.
#[inline]
#[target_feature(enable = "ssse3")]
fn quad_invalid<const CANONICAL: bool>(quad: __m128i, first: __m128i) -> __m128i {
    let (value, rest): (__m128i, __m128i) = quad_value(quad, first);
    // A 1st digit above 82 times `85^4` is too big.
    // Below it, the value only wraps when it's too big.
    let sign: __m128i = _mm_set1_epi32(i32::MIN);
    let wrapped: __m128i = _mm_cmpgt_epi32(_mm_xor_si128(rest, sign), _mm_xor_si128(value, sign));
    let too_big: __m128i = _mm_or_si128(_mm_cmpgt_epi32(first, _mm_set1_epi32(82)), wrapped);
    if CANONICAL {
        // Ascii85 encodes a block of zeros as `z`. So a zero group isn't canonical.
        _mm_or_si128(too_big, _mm_cmpeq_epi32(value, _mm_setzero_si128()))
    } else {
        too_big
    }
}

/// Gets the position of a digit of a group in its quad.
///
/// # Note
/// - The `digit` is from `1` to `4`. The `i` is the index of the group in the quad.
/// - The quad has the 2nd to 5th digits, in order.
const fn quad_position(digit: usize, i: usize) -> usize {
    i * 4 + digit - 1
}

/// Creates the `CHAR_SHUFFLES`.
const fn char_shuffles() -> [[[u8; 16]; 3]; 5] {
    let mut shuffles: [[[u8; 16]; 3]; 5] = [[[NONE; 16]; 3]; 5];
    let mut c: usize = 0;
    while c < 80 {
        let k: usize = c / 16;
        let (group, digit): (usize, usize) = (c / 5, c % 5);
        if digit == 0 {
            shuffles[k][2][c % 16] = group as u8;
        } else {
            let slot: usize = quad_slot(k, group);
            shuffles[k][slot][c % 16] = quad_position(digit, group % 4) as u8;
        }
        c += 1;
    }
    shuffles
}

/// Gets the index of the shuffle of 16 chars that looks up the quad of a group.
///
/// # Note
/// - The `k` is the index of the 16 chars.
/// - It's `0` for the quad `k - 1` and for the first 16 chars. It's `1` for the quad `k`.
const fn quad_slot(k: usize, group: usize) -> usize {
    if group / 4 == k.saturating_sub(1) {
        0
    } else {
        1
    }
}

/// Creates the `QUAD_CHAR_SHUFFLES`.
const fn quad_char_shuffles() -> [[u8; 16]; 3] {
    let mut shuffles: [[u8; 16]; 3] = [[NONE; 16]; 3];
    let mut c: usize = 0;
    while c < 20 {
        let (group, digit): (usize, usize) = (c / 5, c % 5);
        if c >= 16 {
            shuffles[2][c - 16] = quad_position(digit, group) as u8;
        } else if digit == 0 {
            shuffles[1][c] = group as u8;
        } else {
            shuffles[0][c] = quad_position(digit, group) as u8;
        }
        c += 1;
    }
    shuffles
}

/// Creates the `DIGIT_SHUFFLES`.
const fn digit_shuffles() -> [[[u8; 16]; 4]; 4] {
    let mut shuffles: [[[u8; 16]; 4]; 4] = [[[NONE; 16]; 4]; 4];
    let mut n: usize = 0;
    while n < 80 {
        let (quad, i, digit): (usize, usize, usize) = (n / 20, n % 20 / 5, n % 5);
        // The quad is in the 16 digits it starts in and the next 16.
        let c: usize = n - quad * 20 / 16 * 16;
        let (from, index): (usize, usize) = (c / 16, c % 16);
        if digit == 0 {
            shuffles[quad][2 + from][i * 4] = index as u8;
        } else {
            shuffles[quad][from][quad_position(digit, i)] = index as u8;
        }
        n += 1;
    }
    shuffles
}

/// Creates the `QUAD_DIGIT_SHUFFLES`.
const fn quad_digit_shuffles() -> [[u8; 16]; 3] {
    let mut shuffles: [[u8; 16]; 3] = [[NONE; 16]; 3];
    let mut c: usize = 0;
    while c < 20 {
        let (i, digit): (usize, usize) = (c / 5, c % 5);
        if digit == 0 {
            shuffles[2][i * 4] = c as u8;
        } else if c < 16 {
            shuffles[0][quad_position(digit, i)] = c as u8;
        } else {
            // The last 4 chars are at the end of the second load. It starts 4 chars in.
            shuffles[1][quad_position(digit, i)] = (c - 4) as u8;
        }
        c += 1;
    }
    shuffles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_85::Variant;

    #[test]
    fn has_only_invalid_values_outside_the_loaded_chars() {
        for variant in [Variant::Z85, Variant::Ascii85, Variant::Git] {
            let values: &[u8; 256] = variant.values();
            for c in (0..32).chain(127..256) {
                assert_eq!(values[c], INVALID, "variant={variant:?} c={c}");
            }
        }
    }

    #[test]
    fn has_3_runs_of_chars_in_each_variant() {
        for variant in [Variant::Z85, Variant::Ascii85, Variant::Git] {
            let chars: &[u8; 85] = variant.chars();
            for run in [0..10, 10..36, 36..62] {
                for i in run.start + 1..run.end {
                    assert_eq!(chars[i], chars[i - 1] + 1, "variant={variant:?} i={i}");
                }
            }
        }
    }
}
