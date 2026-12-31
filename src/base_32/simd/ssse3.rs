use crate::base_32::{Alphabet, Base32};
use crate::util::has_ssse3;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_add_epi64, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8,
    _mm_cmpgt_epi8, _mm_extract_epi16, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16,
    _mm_mul_epu32, _mm_mulhi_epu16, _mm_or_si128, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16,
    _mm_set1_epi32, _mm_setr_epi8, _mm_setr_epi16, _mm_setzero_si128, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm_srli_epi64, _mm_storel_epi64, _mm_storeu_si128,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_add_epi64, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8,
    _mm_cmpgt_epi8, _mm_extract_epi16, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16,
    _mm_mul_epu32, _mm_mulhi_epu16, _mm_or_si128, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16,
    _mm_set1_epi32, _mm_setr_epi8, _mm_setr_epi16, _mm_setzero_si128, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm_srli_epi64, _mm_storel_epi64, _mm_storeu_si128,
};
use core::mem::MaybeUninit;

/// The constants to encode groups with a config.
///
/// # Note
/// - The values are encoded with lookups if `LOOKUP`.
#[must_use]
#[derive(Copy, Clone)]
pub(super) struct Encoding<const LOOKUP: bool> {
    /// The value of the 1st char in the 2nd run.
    pub(super) split: __m128i,

    /// The extra offset of the values below the split.
    pub(super) low: __m128i,

    /// The offset from the values of the 2nd run to their chars.
    pub(super) high: __m128i,

    pub(super) chars: [__m128i; 2],
    pub(super) shuffles: [__m128i; 2],
    pub(super) end_shuffles: [__m128i; 2],
}

/// The constants to decode groups with a config.
///
/// # Note
/// - The chars are decoded with the lookup if `LOOKUP`.
#[must_use]
#[derive(Copy, Clone)]
pub(super) struct Decoding<const LOOKUP: bool> {
    pub(super) shifts: __m128i,
    pub(super) lookup: [__m128i; 4],
}

impl<const LOOKUP: bool> Encoding<LOOKUP> {
    //! Construction

    /// Creates the [Encoding].
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn new(base_32: &Base32) -> Self {
        let split: u8 = Self::split_value(base_32.alphabet());
        let chars: &[u8; 32] = base_32.chars();
        let high: u8 = chars[split as usize].wrapping_sub(split);
        // SAFETY: The `chars` are 32 bytes. The loads are unaligned.
        let lookup: [__m128i; 2] = unsafe {
            [0, 16].map(|start: usize| _mm_loadu_si128(chars.as_ptr().add(start).cast::<__m128i>()))
        };
        let (shuffles, end_shuffles): ([__m128i; 2], [__m128i; 2]) = Self::shuffles();
        Self {
            split: _mm_set1_epi8(split as i8),
            low: _mm_set1_epi8(chars[0].wrapping_sub(high) as i8),
            high: _mm_set1_epi8(high as i8),
            chars: lookup,
            shuffles,
            end_shuffles,
        }
    }

    /// Gets the value that splits the chars of an alphabet into 2 runs.
    ///
    /// # Note
    /// - The values below the split are offset from the 1st char.
    /// - The others are offset from the char of the split.
    /// - It's `0` for Crockford's alphabet and z-base-32. They are encoded with lookups.
    #[inline(always)]
    fn split_value(alphabet: Alphabet) -> u8 {
        match alphabet {
            Alphabet::Standard => 26,
            Alphabet::Hex => 10,
            Alphabet::Crockford | Alphabet::ZBase32 => 0,
        }
    }

    /// Creates the shuffles of the groups of a block and then the shuffles of its end.
    ///
    /// # Note
    /// - Each lane gets the 2 bytes that hold the bits of its char, in big-endian order.
    /// - The last load of a block starts 6 bytes before its last 2 groups.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn shuffles() -> ([__m128i; 2], [__m128i; 2]) {
        let first: __m128i = _mm_setr_epi8(1, 0, 1, 0, 2, 1, 2, 1, 3, 2, 4, 3, 4, 3, 4, 4);
        let shuffles: [__m128i; 2] = [first, _mm_add_epi8(first, _mm_set1_epi8(5))];
        let six: __m128i = _mm_set1_epi8(6);
        (
            shuffles,
            shuffles.map(|shuffle: __m128i| _mm_add_epi8(shuffle, six)),
        )
    }
}

impl<const LOOKUP: bool> Encoding<LOOKUP> {
    //! Encoding

    /// Encodes the rest of the full groups 2 at a time and gets how many bytes are encoded in all.
    ///
    /// # Note
    /// - The rest starts after the `encoded` bytes.
    /// - The `data` must have at least 16 bytes.
    /// - This lets the last group be encoded with the group before it.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn encode_rest(
        &self,
        data: &[u8],
        encoded: usize,
        target: &mut [MaybeUninit<u8>],
    ) -> usize {
        let end: usize = data.len() / 5 * 5;
        let mut start: usize = encoded;
        while start + 10 <= end {
            self.encode_10_bytes(data, start, &mut target[start / 5 * 8..]);
            start += 10;
        }
        if start < end {
            // The last group is encoded with the group before it.
            // That group is encoded again as the same chars.
            self.encode_10_bytes(data, end - 10, &mut target[(end - 10) / 5 * 8..]);
        }
        end
    }

    /// Encodes 2 groups of bytes as 16 chars.
    ///
    /// # Note
    /// - The `shuffles` pick the groups from the `bytes`.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_groups(&self, bytes: __m128i, shuffles: [__m128i; 2]) -> __m128i {
        let shifts: __m128i = char_shifts();
        let mask: __m128i = _mm_set1_epi16(0x1F);
        let first: __m128i = _mm_mulhi_epu16(_mm_shuffle_epi8(bytes, shuffles[0]), shifts);
        let second: __m128i = _mm_mulhi_epu16(_mm_shuffle_epi8(bytes, shuffles[1]), shifts);
        let values: __m128i =
            _mm_packus_epi16(_mm_and_si128(first, mask), _mm_and_si128(second, mask));
        self.chars(values)
    }

    /// Encodes 16 5-bit values as chars.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn chars(&self, values: __m128i) -> __m128i {
        if LOOKUP {
            // A shuffle uses the low 4 bits of each value.
            // So the values from 16 pick from the 2nd half.
            let first: __m128i = _mm_shuffle_epi8(self.chars[0], values);
            let second: __m128i = _mm_shuffle_epi8(self.chars[1], values);
            let high: __m128i = _mm_cmpgt_epi8(values, _mm_set1_epi8(15));
            _mm_or_si128(_mm_and_si128(high, second), _mm_andnot_si128(high, first))
        } else {
            let below: __m128i = _mm_cmpgt_epi8(self.split, values);
            let offsets: __m128i = _mm_add_epi8(self.high, _mm_and_si128(below, self.low));
            _mm_add_epi8(values, offsets)
        }
    }

    /// Encodes a block of 8 groups.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_block(&self, block: &[u8; 40], target: &mut [MaybeUninit<u8>; 64]) {
        for (i, start) in [0, 10, 20, 24].into_iter().enumerate() {
            // SAFETY: The loads are 16 bytes from 0, 10, 20 and 24. So they end in the `block`.
            // They're unaligned.
            let bytes: __m128i =
                unsafe { _mm_loadu_si128(block.as_ptr().add(start).cast::<__m128i>()) };
            let shuffles: [__m128i; 2] = if i == 3 {
                self.end_shuffles
            } else {
                self.shuffles
            };
            let chars: __m128i = self.encode_groups(bytes, shuffles);
            // SAFETY: The stores are 16 bytes from 0, 16, 32 and 48. So they end in the `target`.
            // They're unaligned.
            unsafe { _mm_storeu_si128(target.as_mut_ptr().add(i * 16).cast::<__m128i>(), chars) };
        }
    }

    /// Encodes the 2 groups at an index into the first 16 bytes of the target.
    ///
    /// # Note
    /// - The `data` must have at least 16 bytes. The groups are loaded as 16 bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_10_bytes(&self, data: &[u8], start: usize, target: &mut [MaybeUninit<u8>]) {
        // The load starts earlier near the end of the `data`.
        // The shuffles skip the extra bytes.
        let load: usize = start.min(data.len() - 16);
        let skip: __m128i = _mm_set1_epi8((start - load) as i8);
        // SAFETY: The load is 16 bytes from at least 16 bytes before the end of the `data`.
        // It's unaligned.
        let bytes: __m128i =
            unsafe { _mm_loadu_si128(data[load..load + 16].as_ptr().cast::<__m128i>()) };
        let shuffles: [__m128i; 2] = [
            _mm_add_epi8(self.shuffles[0], skip),
            _mm_add_epi8(self.shuffles[1], skip),
        ];
        let chars: __m128i = self.encode_groups(bytes, shuffles);
        // SAFETY: The 2 groups encode as 16 bytes. The slice checks that the `target` has them.
        // The store is unaligned.
        unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), chars) };
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Construction

    /// Creates the [Decoding].
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn new(base_32: &Base32) -> Self {
        let shifts: [u8; 16] = base_32.shifts();
        let lookup: &[u8; 64] = base_32.lookup();
        // SAFETY: The `shifts` are 16 bytes. The `lookup` is 64 bytes. The loads are unaligned.
        unsafe {
            Self {
                shifts: _mm_loadu_si128(shifts.as_ptr().cast::<__m128i>()),
                lookup: [0, 16, 32, 48].map(|start: usize| {
                    _mm_loadu_si128(lookup.as_ptr().add(start).cast::<__m128i>())
                }),
            }
        }
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Decoding

    /// Decodes the rest of the full groups 2 at a time and gets how many chars are decoded in all.
    ///
    /// # Note
    /// - The rest starts after the `decoded` chars.
    /// - The `data` must have at least 16 chars.
    /// - This lets the last group be decoded with the group before it.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn decode_rest(
        &self,
        data: &[u8],
        decoded: usize,
        target: &mut [MaybeUninit<u8>],
    ) -> usize {
        let end: usize = data.len() / 8 * 8;
        let mut start: usize = decoded;
        // Each block can store 16 bytes directly while there is slack past its 10 decoded bytes.
        while start + 16 <= end && start / 8 * 5 + 16 <= target.len() {
            // SAFETY: The slice checks that there are 16 chars. The load is unaligned.
            let chars: __m128i =
                unsafe { _mm_loadu_si128(data[start..start + 16].as_ptr().cast::<__m128i>()) };
            let bytes: __m128i = self.decode_groups(chars);
            let out: usize = start / 8 * 5;
            // SAFETY: The slice checks that the `target` has 16 bytes. The store is unaligned.
            unsafe {
                _mm_storeu_si128(target[out..out + 16].as_mut_ptr().cast::<__m128i>(), bytes)
            };
            start += 16;
        }
        while start + 16 <= end {
            self.decode_16_chars(&data[start..], &mut target[start / 8 * 5..]);
            start += 16;
        }
        if start < end {
            // The last group is decoded with the group before it.
            // That group is decoded again as the same bytes.
            self.decode_16_chars(&data[end - 16..], &mut target[(end - 16) / 8 * 5..]);
        }
        end
    }

    /// Decodes 2 groups of chars into the first 10 bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_groups(&self, chars: __m128i) -> __m128i {
        let values: __m128i = self.values(chars);
        // The values are below 32. So the multiplies and adds pack the bits without carries.
        let pairs: __m128i = _mm_maddubs_epi16(values, _mm_set1_epi16(0x0120));
        let quads: __m128i = _mm_madd_epi16(pairs, _mm_set1_epi32(0x0001_0400));
        let high_quads: __m128i = _mm_mul_epu32(quads, _mm_set1_epi32(1 << 20));
        let groups: __m128i = _mm_add_epi64(high_quads, _mm_srli_epi64::<32>(quads));
        _mm_shuffle_epi8(groups, group_bytes())
    }

    /// Decodes 16 chars as 5-bit values.
    ///
    /// # Note
    /// - Chars decode like [Base32::decode_char]. So invalid data decodes the same as with the
    ///   scalar decoding.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn values(&self, chars: __m128i) -> __m128i {
        if LOOKUP {
            self.lookup_values(chars)
        } else {
            let high: __m128i = _mm_and_si128(_mm_srli_epi16::<4>(chars), _mm_set1_epi8(0x0F));
            let shifts: __m128i = _mm_shuffle_epi8(self.shifts, high);
            _mm_and_si128(_mm_add_epi8(chars, shifts), _mm_set1_epi8(0x1F))
        }
    }

    /// Decodes 16 chars as 5-bit values with the lookup.
    ///
    /// # Note
    /// - The lookup is indexed by [lookup_index](crate::base_32::decode::lookup_index).
    /// - A shuffle uses the low 4 bits of each index. So each 16-byte row of the lookup is masked
    ///   to its indexes.
    /// - The 1st row only has chars that no alphabet has. They are `0` in the lookup. So the 1st
    ///   row is skipped.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn lookup_values(&self, chars: __m128i) -> __m128i {
        // Only bit 6 is kept before the 16-bit shift. So no bit moves into another byte.
        let letter: __m128i = _mm_srli_epi16::<1>(_mm_and_si128(chars, _mm_set1_epi8(0x40)));
        let index: __m128i = _mm_or_si128(_mm_and_si128(chars, _mm_set1_epi8(0x1F)), letter);
        let row: __m128i = _mm_and_si128(index, _mm_set1_epi8(0x30));
        let mut values: __m128i = _mm_setzero_si128();
        for (i, lookup) in self.lookup.iter().enumerate().skip(1) {
            let in_row: __m128i = _mm_cmpeq_epi8(row, _mm_set1_epi8(i as i8 * 16));
            let row_values: __m128i = _mm_shuffle_epi8(*lookup, index);
            values = _mm_or_si128(values, _mm_and_si128(in_row, row_values));
        }
        values
    }

    /// Decodes the first 2 groups into the first 10 bytes of the target.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_16_chars(&self, chars: &[u8], target: &mut [MaybeUninit<u8>]) {
        // SAFETY: The slice checks that there are 16 `chars`. The load is unaligned.
        let bytes: __m128i =
            self.decode_groups(unsafe { _mm_loadu_si128(chars[..16].as_ptr().cast::<__m128i>()) });
        let target: &mut [MaybeUninit<u8>] = &mut target[..10];
        // SAFETY: The `target` has 10 bytes.
        // That is the 8-byte store and the unaligned 2-byte write after it.
        unsafe {
            _mm_storel_epi64(target.as_mut_ptr().cast::<__m128i>(), bytes);
            let last: u16 = _mm_extract_epi16::<4>(bytes) as u16;
            target
                .as_mut_ptr()
                .add(8)
                .cast::<u16>()
                .write_unaligned(last);
        }
    }
}

/// Encodes the start of the data without padding and gets how many bytes it encoded.
///
/// # Note
/// - Only full groups are encoded.
/// - The `target` length must be exactly the unpadded encoded length.
#[inline]
pub(crate) fn encode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < 16 || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe {
        if base_32.alphabet().is_lookup() {
            encode_blocks_ssse3::<true>(base_32, data, target)
        } else {
            encode_blocks_ssse3::<false>(base_32, data, target)
        }
    }
}

/// The SSSE3 implementation of [encode_blocks].
///
/// # Note
/// - The values are encoded with lookups if `LOOKUP`.
#[target_feature(enable = "ssse3")]
fn encode_blocks_ssse3<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let encoding: Encoding<LOOKUP> = Encoding::new(base_32);
    let blocks: &[[u8; 40]] = data.as_chunks::<40>().0;
    for (block, target) in blocks.iter().zip(target.as_chunks_mut::<64>().0) {
        encoding.encode_block(block, target);
    }
    encoding.encode_rest(data, blocks.len() * 40, target)
}

/// Decodes the start of the unpadded data and gets how many chars it decoded.
///
/// # Note
/// - Only full groups are decoded.
/// - The `target` length must be exactly the decoded length.
#[inline]
pub(crate) fn decode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if data.len() < 16 || !has_ssse3() {
        return 0;
    }
    // SAFETY: The CPU supports SSSE3.
    unsafe {
        if base_32.alphabet().is_lookup() {
            decode_blocks_ssse3::<true>(base_32, data, target)
        } else {
            decode_blocks_ssse3::<false>(base_32, data, target)
        }
    }
}

/// The SSSE3 implementation of [decode_blocks].
///
/// # Note
/// - The chars are decoded with the lookup if `LOOKUP`.
#[target_feature(enable = "ssse3")]
fn decode_blocks_ssse3<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    Decoding::<LOOKUP>::new(base_32).decode_rest(data, 0, target)
}

/// Gets the multipliers of the 16-bit lanes of a group, one per char.
///
/// # Note
/// - They shift the bits of each char to the bottom of the high 16 bits.
#[inline]
#[target_feature(enable = "ssse3")]
pub(super) fn char_shifts() -> __m128i {
    _mm_setr_epi16(32, 1024, 128, 4096, 512, 64, 2048, 256)
}

/// Gets the shuffle of the low 5 bytes of each 64-bit lane into the first 10 bytes.
///
/// # Note
/// - The bytes are in big-endian order.
#[inline]
#[target_feature(enable = "ssse3")]
pub(super) fn group_bytes() -> __m128i {
    _mm_setr_epi8(4, 3, 2, 1, 0, 12, 11, 10, 9, 8, -1, -1, -1, -1, -1, -1)
}
