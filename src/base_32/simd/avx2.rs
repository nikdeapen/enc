use crate::base_32::Base32;
use crate::base_32::simd::ssse3;
use crate::util::has_avx2;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, __m256i, _mm_loadu_si128, _mm_storeu_si128, _mm256_add_epi8, _mm256_add_epi64,
    _mm256_and_si256, _mm256_andnot_si256, _mm256_broadcastsi128_si256, _mm256_castsi128_si256,
    _mm256_castsi256_si128, _mm256_cmpeq_epi8, _mm256_cmpgt_epi8, _mm256_extracti128_si256,
    _mm256_inserti128_si256, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_maddubs_epi16,
    _mm256_mul_epu32, _mm256_mulhi_epu16, _mm256_or_si256, _mm256_packus_epi16, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_srli_epi16, _mm256_srli_epi64, _mm256_storeu_si256,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, __m256i, _mm_loadu_si128, _mm_storeu_si128, _mm256_add_epi8, _mm256_add_epi64,
    _mm256_and_si256, _mm256_andnot_si256, _mm256_broadcastsi128_si256, _mm256_castsi128_si256,
    _mm256_castsi256_si128, _mm256_cmpeq_epi8, _mm256_cmpgt_epi8, _mm256_extracti128_si256,
    _mm256_inserti128_si256, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_maddubs_epi16,
    _mm256_mul_epu32, _mm256_mulhi_epu16, _mm256_or_si256, _mm256_packus_epi16, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_srli_epi16, _mm256_srli_epi64, _mm256_storeu_si256,
};
use core::mem::MaybeUninit;

/// The constants to encode groups with a config, in both halves.
///
/// # Note
/// - The values are encoded with lookups if `LOOKUP`.
#[must_use]
#[derive(Copy, Clone)]
struct Encoding<const LOOKUP: bool> {
    /// The value of the 1st char in the 2nd run.
    split: __m256i,

    /// The extra offset of the values below the split.
    low: __m256i,

    /// The offset from the values of the 2nd run to their chars.
    high: __m256i,

    chars: [__m256i; 2],
    shuffles: [__m256i; 2],
    end_shuffles: [__m256i; 2],
}

/// The constants to decode groups with a config, in both halves.
///
/// # Note
/// - The chars are decoded with the lookup if `LOOKUP`.
#[must_use]
#[derive(Copy, Clone)]
struct Decoding<const LOOKUP: bool> {
    shifts: __m256i,
    lookup: [__m256i; 4],
}

/// Joins the low and the high half.
#[inline]
#[target_feature(enable = "avx2")]
fn join(low: __m128i, high: __m128i) -> __m256i {
    _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(low), high)
}

/// Loads the 16 bytes at each index into its half.
#[inline]
#[target_feature(enable = "avx2")]
fn load_halves(data: &[u8], low: usize, high: usize) -> __m256i {
    // SAFETY: Both loads are 16 bytes in the `data`. They're unaligned.
    let (low, high): (__m128i, __m128i) = unsafe {
        (
            _mm_loadu_si128(data[low..low + 16].as_ptr().cast::<__m128i>()),
            _mm_loadu_si128(data[high..high + 16].as_ptr().cast::<__m128i>()),
        )
    };
    join(low, high)
}

impl<const LOOKUP: bool> Encoding<LOOKUP> {
    //! Construction

    /// Creates the [Encoding].
    ///
    /// # Note
    /// - The end shuffles have the shuffles in the low half.
    /// - Only the high half loads the end of a block.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(narrow: &ssse3::Encoding<LOOKUP>) -> Self {
        Self {
            split: _mm256_broadcastsi128_si256(narrow.split),
            low: _mm256_broadcastsi128_si256(narrow.low),
            high: _mm256_broadcastsi128_si256(narrow.high),
            chars: narrow
                .chars
                .map(|chars: __m128i| _mm256_broadcastsi128_si256(chars)),
            shuffles: narrow
                .shuffles
                .map(|shuffle: __m128i| _mm256_broadcastsi128_si256(shuffle)),
            end_shuffles: [0, 1].map(|i: usize| join(narrow.shuffles[i], narrow.end_shuffles[i])),
        }
    }
}

impl<const LOOKUP: bool> Encoding<LOOKUP> {
    //! Encoding

    /// Encodes 4 groups of bytes as 32 chars.
    ///
    /// # Note
    /// - The `shuffles` pick the groups from the halves of the `bytes`.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn encode_groups(&self, bytes: __m256i, shuffles: [__m256i; 2]) -> __m256i {
        // The multiplies shift each lane right. So the bits of its char are at the bottom.
        let shifts: __m256i = _mm256_broadcastsi128_si256(ssse3::char_shifts());
        let mask: __m256i = _mm256_set1_epi16(0x1F);
        let first: __m256i = _mm256_mulhi_epu16(_mm256_shuffle_epi8(bytes, shuffles[0]), shifts);
        let second: __m256i = _mm256_mulhi_epu16(_mm256_shuffle_epi8(bytes, shuffles[1]), shifts);
        let values: __m256i = _mm256_packus_epi16(
            _mm256_and_si256(first, mask),
            _mm256_and_si256(second, mask),
        );
        self.chars(values)
    }

    /// Encodes 32 5-bit values as chars.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn chars(&self, values: __m256i) -> __m256i {
        if LOOKUP {
            // A shuffle uses the low 4 bits of each value.
            // So the values from 16 pick from the 2nd half.
            let first: __m256i = _mm256_shuffle_epi8(self.chars[0], values);
            let second: __m256i = _mm256_shuffle_epi8(self.chars[1], values);
            let high: __m256i = _mm256_cmpgt_epi8(values, _mm256_set1_epi8(15));
            _mm256_or_si256(
                _mm256_and_si256(high, second),
                _mm256_andnot_si256(high, first),
            )
        } else {
            let below: __m256i = _mm256_cmpgt_epi8(self.split, values);
            let offsets: __m256i = _mm256_add_epi8(self.high, _mm256_and_si256(below, self.low));
            _mm256_add_epi8(values, offsets)
        }
    }

    /// Encodes a block of 8 groups.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn encode_block(&self, block: &[u8; 40], target: &mut [MaybeUninit<u8>; 64]) {
        // The last load starts 6 bytes before the last 2 groups. So the block isn't read past.
        let first: __m256i = self.encode_groups(load_halves(block, 0, 10), self.shuffles);
        let second: __m256i = self.encode_groups(load_halves(block, 20, 24), self.end_shuffles);
        let target: *mut __m256i = target.as_mut_ptr().cast::<__m256i>();
        // SAFETY: The `target` is 64 bytes. The stores are unaligned.
        unsafe {
            _mm256_storeu_si256(target, first);
            _mm256_storeu_si256(target.add(1), second);
        }
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Construction

    /// Creates the [Decoding].
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(narrow: &ssse3::Decoding<LOOKUP>) -> Self {
        Self {
            shifts: _mm256_broadcastsi128_si256(narrow.shifts),
            lookup: narrow
                .lookup
                .map(|lookup: __m128i| _mm256_broadcastsi128_si256(lookup)),
        }
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Decoding

    /// Decodes the 2 groups of chars in each half into its first 10 bytes.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn decode_groups(&self, chars: __m256i) -> __m256i {
        let values: __m256i = self.values(chars);
        // The values are below 32. So the multiplies and adds pack the bits without carries.
        let pairs: __m256i = _mm256_maddubs_epi16(values, _mm256_set1_epi16(0x0120));
        let quads: __m256i = _mm256_madd_epi16(pairs, _mm256_set1_epi32(0x0001_0400));
        let high_quads: __m256i = _mm256_mul_epu32(quads, _mm256_set1_epi32(1 << 20));
        let groups: __m256i = _mm256_add_epi64(high_quads, _mm256_srli_epi64::<32>(quads));
        _mm256_shuffle_epi8(groups, _mm256_broadcastsi128_si256(ssse3::group_bytes()))
    }

    /// Decodes 32 chars as 5-bit values.
    ///
    /// # Note
    /// - Chars decode like [Base32::decode_char]. So invalid data decodes the same as with the
    ///   scalar decoding.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn values(&self, chars: __m256i) -> __m256i {
        if LOOKUP {
            self.lookup_values(chars)
        } else {
            let high: __m256i =
                _mm256_and_si256(_mm256_srli_epi16::<4>(chars), _mm256_set1_epi8(0x0F));
            let shifts: __m256i = _mm256_shuffle_epi8(self.shifts, high);
            _mm256_and_si256(_mm256_add_epi8(chars, shifts), _mm256_set1_epi8(0x1F))
        }
    }

    /// Decodes 32 chars as 5-bit values with the lookup.
    ///
    /// # Note
    /// - It works like [ssse3::Decoding::lookup_values].
    #[inline]
    #[target_feature(enable = "avx2")]
    fn lookup_values(&self, chars: __m256i) -> __m256i {
        // Only bit 6 is kept before the 16-bit shift. So no bit moves into another byte.
        let letter: __m256i =
            _mm256_srli_epi16::<1>(_mm256_and_si256(chars, _mm256_set1_epi8(0x40)));
        let index: __m256i =
            _mm256_or_si256(_mm256_and_si256(chars, _mm256_set1_epi8(0x1F)), letter);
        let row: __m256i = _mm256_and_si256(index, _mm256_set1_epi8(0x30));
        let mut values: __m256i = _mm256_setzero_si256();
        for (i, lookup) in self.lookup.iter().enumerate().skip(1) {
            let in_row: __m256i = _mm256_cmpeq_epi8(row, _mm256_set1_epi8(i as i8 * 16));
            let row_values: __m256i = _mm256_shuffle_epi8(*lookup, index);
            values = _mm256_or_si256(values, _mm256_and_si256(in_row, row_values));
        }
        values
    }
}

/// Encodes the start of the data without padding and gets how many bytes it encoded.
///
/// # Note
/// - It encodes 40 bytes at a time with AVX2.
/// - Only full groups are encoded.
/// - The `target` length must be exactly the unpadded encoded length.
#[inline]
pub(crate) fn encode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < 40 || !has_avx2() {
        return ssse3::encode_blocks(base_32, data, target);
    }
    // SAFETY: The CPU supports AVX2.
    unsafe {
        if base_32.alphabet().is_lookup() {
            encode_blocks_avx2::<true>(base_32, data, target)
        } else {
            encode_blocks_avx2::<false>(base_32, data, target)
        }
    }
}

/// The AVX2 implementation of [encode_blocks].
///
/// # Note
/// - The values are encoded with lookups if `LOOKUP`.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn encode_blocks_avx2<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let narrow: ssse3::Encoding<LOOKUP> = ssse3::Encoding::new(base_32);
    let encoding: Encoding<LOOKUP> = Encoding::new(&narrow);
    let blocks: &[[u8; 40]] = data.as_chunks::<40>().0;
    for (block, target) in blocks.iter().zip(target.as_chunks_mut::<64>().0) {
        encoding.encode_block(block, target);
    }
    narrow.encode_rest(data, blocks.len() * 40, target)
}

/// Decodes the start of the unpadded data and gets how many chars it decoded.
///
/// # Note
/// - It decodes 32 chars at a time with AVX2.
/// - Only full groups are decoded.
/// - The `target` length must be exactly the decoded length.
#[inline]
pub(crate) fn decode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < 64 || !has_avx2() {
        return ssse3::decode_blocks(base_32, data, target);
    }
    // SAFETY: The CPU supports AVX2.
    unsafe {
        if base_32.alphabet().is_lookup() {
            decode_blocks_avx2::<true>(base_32, data, target)
        } else {
            decode_blocks_avx2::<false>(base_32, data, target)
        }
    }
}

/// The AVX2 implementation of [decode_blocks].
///
/// # Note
/// - The chars are decoded with the lookup if `LOOKUP`.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn decode_blocks_avx2<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let narrow: ssse3::Decoding<LOOKUP> = ssse3::Decoding::new(base_32);
    let decoding: Decoding<LOOKUP> = Decoding::new(&narrow);
    let blocks: &[[u8; 32]] = data.as_chunks::<32>().0;
    // Each half is stored as 16 bytes.
    // So the blocks without room for the last are left for the narrow decoding.
    let count: usize = blocks.len().min(target.len().saturating_sub(6) / 20);
    for (i, block) in blocks[..count].iter().enumerate() {
        // SAFETY: The `block` is 32 bytes. The load is unaligned.
        let chars: __m256i = unsafe { _mm256_loadu_si256(block.as_ptr().cast::<__m256i>()) };
        let bytes: __m256i = decoding.decode_groups(chars);
        // SAFETY: The stores end at `i * 20 + 26`. That is at most `count * 20 + 6`.
        // So they're in the `target`.
        unsafe {
            let store: *mut MaybeUninit<u8> = target.as_mut_ptr().add(i * 20);
            _mm_storeu_si128(store.cast::<__m128i>(), _mm256_castsi256_si128(bytes));
            let high: __m128i = _mm256_extracti128_si256::<1>(bytes);
            _mm_storeu_si128(store.add(10).cast::<__m128i>(), high);
        }
    }
    narrow.decode_rest(data, count * 32, target)
}
