use crate::base_45::simd::VALUES;
use crate::util::has_ssse3;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_adds_epu8, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8,
    _mm_cmpgt_epi8, _mm_cmpgt_epi32, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16,
    _mm_movemask_epi8, _mm_mulhi_epu16, _mm_mullo_epi16, _mm_or_si128, _mm_packus_epi16,
    _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32, _mm_setzero_si128, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm_storel_epi64, _mm_storeu_si128, _mm_sub_epi8, _mm_sub_epi16, _mm_subs_epu8,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_adds_epu8, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8,
    _mm_cmpgt_epi8, _mm_cmpgt_epi32, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16,
    _mm_movemask_epi8, _mm_mulhi_epu16, _mm_mullo_epi16, _mm_or_si128, _mm_packus_epi16,
    _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32, _mm_setzero_si128, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm_storel_epi64, _mm_storeu_si128, _mm_sub_epi8, _mm_sub_epi16, _mm_subs_epu8,
};
use core::mem::MaybeUninit;

/// The length of the data that [encode_pairs] needs to encode any of it.
pub(crate) const MIN_PAIRS_LEN: usize = 16;

/// The length of the data that [decode_groups] needs to decode any of it.
pub(crate) const MIN_GROUPS_LEN: usize = 24;

/// The length of the data that [valid_groups] needs to check any of it.
pub(crate) const MIN_VALID_LEN: usize = 24;

/// An index that is out of the range of a shuffle. Its byte is `0`.
const NONE: u8 = 0x80;

/// The shuffle of each 2 bytes into a 16-bit lane in the other order.
static SWAP_BYTES: [u8; 16] = [1, 0, 3, 2, 5, 4, 7, 6, 9, 8, 11, 10, 13, 12, 15, 14];

/// The last 9 chars. They come after the runs of numbers and letters.
static LAST_CHARS: [u8; 16] = *b" $%*+-./:\0\0\0\0\0\0\0";

/// The shuffles of the digit chars of 8 pairs into their 24 chars.
///
/// # Note
/// - The first 16 chars come from the shuffles at 0 and 1.
/// - The last 8 chars come from the shuffles at 2 and 3.
/// - The shuffles at 0 and 2 take the chars of the 1st and 2nd digits.
/// - The shuffles at 1 and 3 take the chars of the 3rd digits.
static CHAR_SHUFFLES: [[u8; 16]; 4] = char_shuffles();

/// The shuffles of the digits of 8 groups into a 32-bit lane per group.
///
/// # Note
/// - The first 4 groups come from the first 16 of the 24 chars. The last 4 come from the last 16.
static GROUP_SHUFFLES: [[u8; 16]; 2] = group_shuffles();

/// The shuffles of the big-endian low 16 bits of the 32-bit lanes of 8 groups.
///
/// # Note
/// - The first 4 groups go into the first 8 bytes. The last 4 go into the last 8.
static BYTE_SHUFFLES: [[u8; 16]; 2] = byte_shuffles();

/// Encodes the start of the data and gets how many bytes it encoded.
///
/// # Note
/// - It encodes full blocks of 8 pairs. So the number of bytes is a multiple of 16.
/// - The `target` has room for 3 chars per pair.
#[inline]
pub(crate) fn encode_pairs(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() < MIN_PAIRS_LEN || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { encode_pairs_ssse3(data, target) }
}

/// The SSSE3 implementation of [encode_pairs].
#[inline(never)]
#[target_feature(enable = "ssse3")]
fn encode_pairs_ssse3(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let mut encoded: usize = 0;
    for (pairs, target) in data
        .as_chunks::<16>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<24>().0)
    {
        encode_8(load(pairs), target);
        encoded += 16;
    }
    encoded
}

/// Encodes 8 big-endian pairs as 24 chars.
#[inline]
#[target_feature(enable = "ssse3")]
fn encode_8(pairs: __m128i, target: &mut [MaybeUninit<u8>; 24]) {
    let values: __m128i = _mm_shuffle_epi8(pairs, load(&SWAP_BYTES));
    let high: __m128i = div_45(values);
    let top: __m128i = div_45(high);
    let factor: __m128i = _mm_set1_epi16(45);
    let low: __m128i = _mm_packus_epi16(
        _mm_sub_epi16(values, _mm_mullo_epi16(high, factor)),
        _mm_sub_epi16(high, _mm_mullo_epi16(top, factor)),
    );
    let low: __m128i = to_chars(low);
    let top: __m128i = to_chars(_mm_packus_epi16(top, top));
    let shuffle = |i: usize, chars: __m128i| _mm_shuffle_epi8(chars, load(&CHAR_SHUFFLES[i]));
    let (head, tail): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) = target.split_at_mut(16);
    store(head, _mm_or_si128(shuffle(0, low), shuffle(1, top)));
    // SAFETY: The `tail` is 8 bytes. The store is unaligned.
    unsafe {
        _mm_storel_epi64(
            tail.as_mut_ptr().cast::<__m128i>(),
            _mm_or_si128(shuffle(2, low), shuffle(3, top)),
        )
    };
}

/// Divides 16-bit values by 45 with an exact multiply by `2^21 / 45`.
#[inline]
#[target_feature(enable = "ssse3")]
fn div_45(values: __m128i) -> __m128i {
    _mm_srli_epi16::<5>(_mm_mulhi_epu16(values, _mm_set1_epi16(46_604_u16 as i16)))
}

/// Maps 16 digits to their chars.
///
/// # Note
/// - The `digits` must be less than 45.
#[inline]
#[target_feature(enable = "ssse3")]
fn to_chars(digits: __m128i) -> __m128i {
    // The letters come 7 chars after the numbers.
    let run: __m128i = _mm_add_epi8(digits, _mm_set1_epi8(b'0' as i8));
    let letters: __m128i =
        _mm_and_si128(_mm_cmpgt_epi8(digits, _mm_set1_epi8(9)), _mm_set1_epi8(7));
    let run: __m128i = _mm_add_epi8(run, letters);

    // A digit before the last 9 chars is a negative index. It shuffles to `0`.
    let index: __m128i = _mm_sub_epi8(digits, _mm_set1_epi8(36));
    let last: __m128i = _mm_shuffle_epi8(load(&LAST_CHARS), index);
    let is_last: __m128i = _mm_cmpgt_epi8(digits, _mm_set1_epi8(35));
    _mm_or_si128(_mm_andnot_si128(is_last, run), last)
}

/// Decodes the start of the data and gets how many chars it decoded.
///
/// # Note
/// - It decodes full blocks of 8 groups. So the number of chars is a multiple of 24.
/// - The `target` has room for 2 bytes per group.
/// - Invalid data decodes the same as with the scalar decoding.
/// - An invalid char is `0`. A group above `u16::MAX` wraps.
#[inline]
pub(crate) fn decode_groups(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    if data.len() < MIN_GROUPS_LEN || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { decode_groups_ssse3(data, target) }
}

/// The SSSE3 implementation of [decode_groups].
#[inline(never)]
#[target_feature(enable = "ssse3")]
fn decode_groups_ssse3(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let values: [__m128i; 4] = load_values();
    let mut decoded: usize = 0;
    for (groups, target) in data
        .as_chunks::<24>()
        .0
        .iter()
        .zip(target.as_chunks_mut::<16>().0)
    {
        let [first, last]: [__m128i; 2] = group_values(values, groups).0;
        let shuffle = |i: usize, values: __m128i| _mm_shuffle_epi8(values, load(&BYTE_SHUFFLES[i]));
        store(target, _mm_or_si128(shuffle(0, first), shuffle(1, last)));
        decoded += 24;
    }
    decoded
}

/// Checks the start of the data and gets how many chars it checked.
///
/// # Note
/// - It checks full blocks of 8 groups. So the number of chars is a multiple of 24.
/// - It's `None` if a block has an invalid char or a group that doesn't fit in 2 bytes.
#[inline]
pub(crate) fn valid_groups(data: &[u8]) -> Option<usize> {
    if data.len() < MIN_VALID_LEN || !has_ssse3() {
        return Some(0);
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe { valid_groups_ssse3(data) }
}

/// The SSSE3 implementation of [valid_groups].
#[inline(never)]
#[target_feature(enable = "ssse3")]
fn valid_groups_ssse3(data: &[u8]) -> Option<usize> {
    let values: [__m128i; 4] = load_values();
    let max: __m128i = _mm_set1_epi32(u16::MAX as i32);
    let mut invalid: __m128i = _mm_setzero_si128();
    let mut checked: usize = 0;
    for chunk in data.as_chunks::<24>().0.chunks(48) {
        for groups in chunk {
            let ([first, last], chars): ([__m128i; 2], __m128i) = group_values(values, groups);
            let too_big: __m128i =
                _mm_or_si128(_mm_cmpgt_epi32(first, max), _mm_cmpgt_epi32(last, max));
            invalid = _mm_or_si128(invalid, _mm_or_si128(chars, too_big));
        }
        if _mm_movemask_epi8(invalid) != 0 {
            return None;
        }
        checked += chunk.len() * 24;
    }
    Some(checked)
}

/// Loads the `VALUES` into registers.
#[inline]
#[target_feature(enable = "ssse3")]
fn load_values() -> [__m128i; 4] {
    core::array::from_fn(|i: usize| load(&VALUES[i * 16..]))
}

/// Gets the values of 8 groups in 32-bit lanes and a mask to check their chars.
///
/// # Note
/// - The first register has the first 4 groups. The second has the last 4.
/// - The values are exact. The low 16 bits are what the scalar decoder gets for every group.
/// - The mask has a set byte if any char isn't a base-45 char.
#[inline]
#[target_feature(enable = "ssse3")]
fn group_values(values: [__m128i; 4], groups: &[u8; 24]) -> ([__m128i; 2], __m128i) {
    // The 2 loads overlap. The first has the first 4 groups and the last has the last 4.
    let loads: [__m128i; 2] = [load(groups), load(&groups[8..])];
    let loads: [__m128i; 2] = loads.map(|chars: __m128i| to_values(values, chars));
    let zero: __m128i = _mm_setzero_si128();
    let invalid: __m128i = _mm_or_si128(
        _mm_cmpeq_epi8(loads[0], zero),
        _mm_cmpeq_epi8(loads[1], zero),
    );
    let lanes: [__m128i; 2] = core::array::from_fn(|i: usize| {
        let digits: __m128i = _mm_subs_epu8(loads[i], _mm_set1_epi8(1));
        let digits: __m128i = _mm_shuffle_epi8(digits, load(&GROUP_SHUFFLES[i]));
        // The 1st and 2nd digits pair as 1 and 45 times them.
        // Then 2025 times the 3rd is added.
        let pairs: __m128i = _mm_maddubs_epi16(digits, _mm_set1_epi32(0x0001_2D01));
        _mm_madd_epi16(pairs, _mm_set1_epi32(0x07E9_0001))
    });
    (lanes, invalid)
}

/// Maps 16 chars to their values plus 1.
///
/// # Note
/// - A char that isn't a base-45 char is `0`.
#[inline]
#[target_feature(enable = "ssse3")]
fn to_values(values: [__m128i; 4], chars: __m128i) -> __m128i {
    let index: __m128i = _mm_sub_epi8(chars, _mm_set1_epi8(b' ' as i8));
    let mut digits: __m128i = _mm_setzero_si128();
    for (i, table) in values.iter().enumerate() {
        // An index out of the 16 of the table has the top bit after the saturating add.
        // So it shuffles to `0`.
        let start: __m128i = _mm_set1_epi8((i * 16) as i8);
        let row: __m128i = _mm_adds_epu8(_mm_sub_epi8(index, start), _mm_set1_epi8(0x70));
        digits = _mm_or_si128(digits, _mm_shuffle_epi8(*table, row));
    }
    digits
}

/// Loads the first 16 bytes.
#[inline]
#[target_feature(enable = "ssse3")]
fn load(bytes: &[u8]) -> __m128i {
    // SAFETY: The slice checks that there are 16 `bytes`. The load is unaligned.
    unsafe { _mm_loadu_si128(bytes[..16].as_ptr().cast::<__m128i>()) }
}

/// Stores 16 bytes at the start of the target.
#[inline]
#[target_feature(enable = "ssse3")]
fn store(target: &mut [MaybeUninit<u8>], bytes: __m128i) {
    // SAFETY: The slice checks that the `target` has 16 bytes. The store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Creates the `CHAR_SHUFFLES`.
const fn char_shuffles() -> [[u8; 16]; 4] {
    let mut shuffles: [[u8; 16]; 4] = [[NONE; 16]; 4];
    let mut c: usize = 0;
    while c < 24 {
        let (pair, digit): (usize, usize) = (c / 3, c % 3);
        let (shuffle, index): (usize, usize) = match digit {
            2 => (1, pair),
            _ => (0, digit * 8 + pair),
        };
        shuffles[c / 16 * 2 + shuffle][c % 16] = index as u8;
        c += 1;
    }
    shuffles
}

/// Creates the `GROUP_SHUFFLES`.
const fn group_shuffles() -> [[u8; 16]; 2] {
    let mut shuffles: [[u8; 16]; 2] = [[NONE; 16]; 2];
    let mut i: usize = 0;
    while i < 12 {
        shuffles[0][i / 3 * 4 + i % 3] = i as u8;
        // The last 4 groups start 4 chars into the load at 8.
        shuffles[1][i / 3 * 4 + i % 3] = (i + 4) as u8;
        i += 1;
    }
    shuffles
}

/// Creates the `BYTE_SHUFFLES`.
const fn byte_shuffles() -> [[u8; 16]; 2] {
    let mut shuffles: [[u8; 16]; 2] = [[NONE; 16]; 2];
    let mut i: usize = 0;
    while i < 4 {
        shuffles[0][i * 2] = (i * 4 + 1) as u8;
        shuffles[0][i * 2 + 1] = (i * 4) as u8;
        shuffles[1][8 + i * 2] = (i * 4 + 1) as u8;
        shuffles[1][8 + i * 2 + 1] = (i * 4) as u8;
        i += 1;
    }
    shuffles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_45::encode::CHARS;

    #[test]
    fn splits_the_chars_into_runs_and_the_last_chars() {
        for (i, c) in CHARS.iter().enumerate() {
            let expected: u8 = match i {
                0..10 => b'0' + i as u8,
                10..36 => b'A' + i as u8 - 10,
                _ => LAST_CHARS[i - 36],
            };
            assert_eq!(*c, expected, "i={i}");
        }
    }
}
