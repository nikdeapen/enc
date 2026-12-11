use crate::base_32::{Alphabet, Base32};
use crate::data::util::{copy_short, has_ssse3, read_short};
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_add_epi64, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8,
    _mm_cmpgt_epi8, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16, _mm_mul_epu32,
    _mm_mulhi_epu16, _mm_or_si128, _mm_packus_epi16, _mm_set_epi64x, _mm_set1_epi8, _mm_set1_epi16,
    _mm_set1_epi32, _mm_setr_epi8, _mm_setr_epi16, _mm_setzero_si128, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm_srli_epi64, _mm_storeu_si128,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_add_epi64, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8,
    _mm_cmpgt_epi8, _mm_loadu_si128, _mm_madd_epi16, _mm_maddubs_epi16, _mm_mul_epu32,
    _mm_mulhi_epu16, _mm_or_si128, _mm_packus_epi16, _mm_set_epi64x, _mm_set1_epi8, _mm_set1_epi16,
    _mm_set1_epi32, _mm_setr_epi8, _mm_setr_epi16, _mm_setzero_si128, _mm_shuffle_epi8,
    _mm_srli_epi16, _mm_srli_epi64, _mm_storeu_si128,
};
use core::mem::MaybeUninit;

/// The vectors to encode groups with a config, which encodes its values with lookups if `LOOKUP`.
#[derive(Copy, Clone)]
pub(super) struct Encoding<const LOOKUP: bool> {
    pub(super) split: __m128i,
    pub(super) low: __m128i,
    pub(super) high: __m128i,
    pub(super) chars: [__m128i; 2],
    pub(super) shuffles: [__m128i; 2],
    pub(super) end_shuffles: [__m128i; 2],
}

impl<const LOOKUP: bool> Encoding<LOOKUP> {
    //! Construction

    /// Creates the vectors to encode groups with the `base_32` config.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn new(base_32: &Base32) -> Self {
        let split: u8 = Self::split_value(base_32.alphabet());
        let chars: &[u8; 32] = base_32.chars();
        let high: u8 = chars[split as usize].wrapping_sub(split);
        // SAFETY: The `chars` are 32 bytes, and the loads are unaligned.
        let lookup: [__m128i; 2] = unsafe {
            [0, 16].map(|start| _mm_loadu_si128(chars.as_ptr().add(start).cast::<__m128i>()))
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

    /// Gets the value of the `alphabet` that splits its chars.
    ///
    /// # Note
    /// - The values below the split are offset from the 1st char, & the others from the char of the split.
    #[inline(always)]
    fn split_value(alphabet: Alphabet) -> u8 {
        match alphabet {
            Alphabet::Standard => 26,
            Alphabet::Hex => 10,
            Alphabet::Crockford | Alphabet::ZBase32 => 0,
        }
    }

    /// Creates the shuffles of the groups of a block, & then the shuffles of its end.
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
        (shuffles, shuffles.map(|shuffle| _mm_add_epi8(shuffle, six)))
    }
}

impl<const LOOKUP: bool> Encoding<LOOKUP> {
    //! Encoding

    /// Encodes the 2 groups the `shuffles` pick from the `bytes` as 16 chars.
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

    /// Encodes the 16 5-bit `values` as chars.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn chars(&self, values: __m128i) -> __m128i {
        if LOOKUP {
            // A shuffle uses the low 4 bits of each value, so the values from 16 pick from the 2nd half.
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

    /// Encodes the 8 groups of the `block` into the `target`.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_block(&self, block: &[u8; 40], target: &mut [MaybeUninit<u8>; 64]) {
        for (i, start) in [0, 10, 20, 24].into_iter().enumerate() {
            // SAFETY: The loads are 16 bytes from 0, 10, 20 & 24, so they end in the `block`, and they're unaligned.
            let bytes: __m128i =
                unsafe { _mm_loadu_si128(block.as_ptr().add(start).cast::<__m128i>()) };
            let shuffles: [__m128i; 2] = if i == 3 {
                self.end_shuffles
            } else {
                self.shuffles
            };
            let chars: __m128i = self.encode_groups(bytes, shuffles);
            // SAFETY: The stores are 16 bytes from 0, 16, 32 & 48, so they end in the `target`, and they're unaligned.
            unsafe { _mm_storeu_si128(target.as_mut_ptr().add(i * 16).cast::<__m128i>(), chars) };
        }
    }

    /// Encodes the `rest` of the data after the blocks into the `target`, which fits its chars.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn encode_rest(&self, rest: &[u8], target: &mut [MaybeUninit<u8>]) {
        let mut encoded: usize = 0;
        // Each 16-byte load holds 2 groups & 6 bytes past them, so the loop leaves fewer than 16 bytes for the tail.
        for (bytes, target) in rest
            .windows(16)
            .step_by(10)
            .zip(target.as_chunks_mut::<16>().0)
        {
            // SAFETY: The `bytes` are 16 bytes, and the load is unaligned.
            let bytes: __m128i = unsafe { _mm_loadu_si128(bytes.as_ptr().cast::<__m128i>()) };
            let chars: __m128i = self.encode_groups(bytes, self.shuffles);
            // SAFETY: The `target` is 16 bytes, and the store is unaligned.
            unsafe { _mm_storeu_si128(target.as_mut_ptr().cast::<__m128i>(), chars) };
            encoded += 10;
        }
        self.encode_tail(&rest[encoded..], &mut target[encoded / 5 * 8..]);
    }

    /// Encodes the `tail` of the data, fewer than 16 bytes, into the `target`, which fits its chars.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) {
        debug_assert!(tail.len() < 16);

        // The bytes past the `tail` are zeros, which fill the last group like the scalar encoding fills it.
        let bytes: __m128i = load_short(tail);
        // The 2nd half has the 3rd group, & the chars of the 4th group are past the `target`.
        let skip: __m128i = _mm_set1_epi8(10);
        let shuffles: [__m128i; 2] = [
            _mm_add_epi8(self.shuffles[0], skip),
            _mm_add_epi8(self.shuffles[1], skip),
        ];
        let mut chars: [MaybeUninit<u8>; 32] = [MaybeUninit::uninit(); 32];
        // SAFETY: The `chars` are 32 bytes, which the 2 stores fill, and the stores are unaligned.
        unsafe {
            let first: __m128i = self.encode_groups(bytes, self.shuffles);
            _mm_storeu_si128(chars.as_mut_ptr().cast::<__m128i>(), first);
            let second: __m128i = self.encode_groups(bytes, shuffles);
            _mm_storeu_si128(chars.as_mut_ptr().add(16).cast::<__m128i>(), second);
        }
        copy_short(&chars[..target.len()], target);
    }
}

/// Encodes the `data` into the `target` with the `base_32` config, without padding.
///
/// Returns the number of `data` bytes encoded. (all of them, or none without SSSE3)
///
/// # Note
/// - The `target` length must be exactly the unpadded encoded length.
#[inline]
pub(crate) fn encode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if !has_ssse3() {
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

/// The `encode_blocks` implementation, which needs SSSE3 to call the intrinsics, & encodes the values with lookups if `LOOKUP`.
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
    let encoded: usize = blocks.len() * 40;
    encoding.encode_rest(&data[encoded..], &mut target[encoded / 5 * 8..]);
    data.len()
}

/// The vectors to decode groups with a config, which decodes its chars with its lookup if `LOOKUP`.
#[derive(Copy, Clone)]
pub(super) struct Decoding<const LOOKUP: bool> {
    pub(super) shifts: __m128i,
    pub(super) lookup: [__m128i; 4],
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Construction

    /// Creates the vectors to decode groups with the `base_32` config.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn new(base_32: &Base32) -> Self {
        let shifts: [u8; 16] = base_32.shifts();
        let lookup: &[u8; 64] = base_32.lookup();
        // SAFETY: The `shifts` are 16 bytes, the `lookup` is 64 bytes, and the loads are unaligned.
        unsafe {
            Self {
                shifts: _mm_loadu_si128(shifts.as_ptr().cast::<__m128i>()),
                lookup: [0, 16, 32, 48]
                    .map(|start| _mm_loadu_si128(lookup.as_ptr().add(start).cast::<__m128i>())),
            }
        }
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Decoding

    /// Decodes the 2 groups of the 16 `chars` as the first 10 bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_groups(&self, chars: __m128i) -> __m128i {
        let values: __m128i = self.values(chars);
        // The values are below 32, so the multiplies & adds pack the bits without carries.
        let pairs: __m128i = _mm_maddubs_epi16(values, _mm_set1_epi16(0x0120));
        let quads: __m128i = _mm_madd_epi16(pairs, _mm_set1_epi32(0x0001_0400));
        let high_quads: __m128i = _mm_mul_epu32(quads, _mm_set1_epi32(1 << 20));
        let groups: __m128i = _mm_add_epi64(high_quads, _mm_srli_epi64::<32>(quads));
        _mm_shuffle_epi8(groups, group_bytes())
    }

    /// Decodes the 16 `chars` as 5-bit values.
    ///
    /// # Note
    /// - Each char is decoded like `Base32::decode_char` decodes it, so invalid data decodes the same as the scalar decoding.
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

    /// Decodes the 16 `chars` as 5-bit values with the lookup, by `lookup_index`.
    ///
    /// # Note
    /// - A shuffle uses the low 4 bits of each index, so each 16-byte row of the lookup is masked to its indexes.
    /// - The 1st row only has chars that no alphabet has, which are `0` in the lookup, so it is skipped.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn lookup_values(&self, chars: __m128i) -> __m128i {
        // Only bit 6 is kept before the 16-bit shift, so no bit moves into the next byte.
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

    /// Decodes the `rest` of the data after the blocks into the `target`, which fits its bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn decode_rest(&self, rest: &[u8], target: &mut [MaybeUninit<u8>]) {
        let blocks: &[[u8; 16]] = rest.as_chunks::<16>().0;
        // Each block is stored as 16 bytes, so the blocks without room for that are left for the tail, which has at most 24 chars.
        let count: usize = blocks.len().min(target.len().saturating_sub(6) / 10);
        for (i, block) in blocks[..count].iter().enumerate() {
            // SAFETY: The `block` is 16 bytes, and the load is unaligned.
            let chars: __m128i = unsafe { _mm_loadu_si128(block.as_ptr().cast::<__m128i>()) };
            // SAFETY: The store ends at `i * 10 + 16`, which is at most `count * 10 + 6`, so it's in the `target`.
            let store: *mut __m128i = unsafe { target.as_mut_ptr().add(i * 10).cast::<__m128i>() };
            // SAFETY: The `store` has 16 bytes, and the store is unaligned.
            unsafe { _mm_storeu_si128(store, self.decode_groups(chars)) };
        }
        self.decode_tail(&rest[count * 16..], &mut target[count * 10..]);
    }

    /// Decodes the `tail` of the data, at most 32 chars, into the `target`, which fits its bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) {
        debug_assert!(tail.len() <= 32);

        // The bytes past the `tail` are zeros, which decode as `0`, so they don't change the bytes of the `tail`.
        let split: usize = tail.len().min(16);
        let chars: [__m128i; 2] = [load_short(&tail[..split]), load_short(&tail[split..])];
        let mut bytes: [MaybeUninit<u8>; 32] = [MaybeUninit::uninit(); 32];
        // SAFETY: The `bytes` are 32 bytes, the stores end at 16 & 26, and they're unaligned.
        unsafe {
            let first: __m128i = self.decode_groups(chars[0]);
            _mm_storeu_si128(bytes.as_mut_ptr().cast::<__m128i>(), first);
            let second: __m128i = self.decode_groups(chars[1]);
            _mm_storeu_si128(bytes.as_mut_ptr().add(10).cast::<__m128i>(), second);
        }
        copy_short(&bytes[..target.len()], target);
    }
}

/// Decodes the unpadded `data` into the `target` with the `base_32` config.
///
/// Returns the number of `data` bytes decoded. (all of them, or none without SSSE3)
///
/// # Note
/// - The `target` length must be exactly the decoded length.
#[inline]
pub(crate) fn decode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    if !has_ssse3() {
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

/// The `decode_blocks` implementation, which needs SSSE3 to call the intrinsics, & decodes the chars with lookups if `LOOKUP`.
#[target_feature(enable = "ssse3")]
fn decode_blocks_ssse3<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    Decoding::<LOOKUP>::new(base_32).decode_rest(data, target);
    data.len()
}

/// Gets the multipliers of each 16-bit lane of 2 groups, which shift the bits of its char to the bottom of the high 16 bits.
#[inline]
#[target_feature(enable = "ssse3")]
pub(super) fn char_shifts() -> __m128i {
    _mm_setr_epi16(32, 1024, 128, 4096, 512, 64, 2048, 256)
}

/// Gets the shuffle of the low 5 bytes of each 64-bit lane, in big-endian order, into the first 10 bytes.
#[inline]
#[target_feature(enable = "ssse3")]
pub(super) fn group_bytes() -> __m128i {
    _mm_setr_epi8(4, 3, 2, 1, 0, 12, 11, 10, 9, 8, -1, -1, -1, -1, -1, -1)
}

/// Loads the `data`, at most 16 bytes, with zeros past it.
#[inline]
#[target_feature(enable = "ssse3")]
fn load_short(data: &[u8]) -> __m128i {
    let value: u128 = read_short(data);
    _mm_set_epi64x((value >> 64) as i64, value as i64)
}
