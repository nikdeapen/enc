use crate::percent::Percent;
use crate::percent::simd::ssse3::{self, Half};
use crate::util::{HIGH_NIBBLE_BITS, has_avx2};
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, __m256i, _mm_loadu_si128, _mm256_add_epi8, _mm256_and_si256, _mm256_andnot_si256,
    _mm256_broadcastsi128_si256, _mm256_castsi256_si128, _mm256_cmpeq_epi8,
    _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_min_epu8, _mm256_movemask_epi8,
    _mm256_or_si256, _mm256_set1_epi8, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_slli_epi16, _mm256_srli_epi16, _mm256_srli_si256, _mm256_storeu_si256, _mm256_sub_epi8,
    _mm256_unpackhi_epi8, _mm256_unpacklo_epi8, _mm256_xor_si256,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, __m256i, _mm_loadu_si128, _mm256_add_epi8, _mm256_and_si256, _mm256_andnot_si256,
    _mm256_broadcastsi128_si256, _mm256_castsi256_si128, _mm256_cmpeq_epi8,
    _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_min_epu8, _mm256_movemask_epi8,
    _mm256_or_si256, _mm256_set1_epi8, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_slli_epi16, _mm256_srli_epi16, _mm256_srli_si256, _mm256_storeu_si256, _mm256_sub_epi8,
    _mm256_unpackhi_epi8, _mm256_unpacklo_epi8, _mm256_xor_si256,
};
use core::mem::MaybeUninit;

/// The data length from which [count_blocks] and [encode_blocks] beat the scalar code.
pub(crate) const MIN_ENCODE_LEN: usize = 16;

/// The data length from which [count_escape_blocks] and [decode_blocks] beat the scalar code.
pub(crate) const MIN_DECODE_LEN: usize = 18;

/// The most target bytes the encoding of a 32-byte block writes.
///
/// # Note
/// - It writes 4 halves of at most 24 bytes.
const ENCODE_BLOCK_WRITE: usize = 96;

/// The most target bytes the decoding of a 32-byte block writes.
///
/// # Note
/// - It writes 3 halves of at most 8 bytes and the 8-byte store of the last.
const DECODE_BLOCK_WRITE: usize = 32;

/// The bits to check if chars are in a class, in both halves.
///
/// # Note
/// - A class is a set of chars. (ex: the chars that a config doesn't escape)
#[must_use]
#[derive(Copy, Clone)]
struct Classes {
    pass_bits: __m256i,
    high_bits: __m256i,
}

/// The vectors to encode blocks with a config, in both halves.
///
/// # Note
/// - The `FORM` is `true` for a form config.
#[must_use]
#[derive(Copy, Clone)]
struct Encoding<const FORM: bool> {
    /// The chars that aren't escaped.
    classes: Classes,

    /// The 16 hex chars, indexed by value.
    chars: __m256i,

    /// The [Percent::plus_xor] in every lane.
    plus: __m256i,
}

/// The 32 chars of a block, the 32 chars after each of them and the 32 chars after those.
#[must_use]
#[derive(Copy, Clone)]
struct Window {
    chars: __m256i,
    next: __m256i,
    after_next: __m256i,
}

/// The vectors to decode blocks with a config, in both halves.
///
/// # Note
/// - The `FORM` is `true` for a form config.
#[must_use]
#[derive(Copy, Clone)]
struct Decoding<const FORM: bool> {
    /// The [Percent::plus_xor] in every lane.
    plus: __m256i,
}

/// The checks of the chars of blocks with a config, in both halves.
#[must_use]
#[derive(Copy, Clone)]
struct Checks {
    /// The chars that are valid as themselves.
    valid: Classes,

    /// The chars that aren't escaped.
    pass: Classes,

    /// The hex letter A in the case of the config, in every lane.
    letter: __m256i,

    canonical: bool,
}

impl Classes {
    //! Construction

    /// Creates the [Classes].
    ///
    /// # Note
    /// - The `pass_bits` have the bit of the high nibble of each char in the class, by low nibble.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(pass_bits: &[u8; 16]) -> Self {
        Self {
            pass_bits: broadcast(pass_bits),
            high_bits: broadcast(&HIGH_NIBBLE_BITS),
        }
    }
}

impl<const FORM: bool> Encoding<FORM> {
    //! Construction

    /// Creates the [Encoding].
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(percent: &Percent) -> Self {
        Self {
            classes: Classes::new(percent.pass_bits()),
            chars: broadcast(percent.hex().chars()),
            plus: _mm256_set1_epi8(percent.plus_xor() as i8),
        }
    }
}

impl Window {
    //! Construction

    /// Creates the [Window].
    ///
    /// # Note
    /// - The window is at the start of the `data`.
    /// - The `data` must have at least 34 bytes.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(data: &[u8]) -> Self {
        Self {
            chars: load(data),
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        }
    }
}

impl<const FORM: bool> Decoding<FORM> {
    //! Construction

    /// Creates the [Decoding].
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(percent: &Percent) -> Self {
        Self {
            plus: _mm256_set1_epi8(percent.plus_xor() as i8),
        }
    }
}

impl Checks {
    //! Construction

    /// Creates the [Checks].
    ///
    /// # Note
    /// - They check if the chars are `canonical` or only valid.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn new(percent: &Percent, canonical: bool) -> Self {
        Self {
            valid: Classes::new(percent.valid_bits()),
            pass: Classes::new(percent.pass_bits()),
            letter: _mm256_set1_epi8(percent.hex().chars()[10] as i8),
            canonical,
        }
    }
}

/// Loads 32 bytes from the start of the data.
#[inline]
#[target_feature(enable = "avx2")]
fn load(data: &[u8]) -> __m256i {
    // SAFETY: The slice checks that there are 32 bytes. The load is unaligned.
    unsafe { _mm256_loadu_si256(data[..32].as_ptr().cast::<__m256i>()) }
}

/// Stores 32 bytes at the start of the target.
#[inline]
#[target_feature(enable = "avx2")]
fn store(target: &mut [MaybeUninit<u8>], bytes: __m256i) {
    // SAFETY: The slice checks that there are 32 bytes. The store is unaligned.
    unsafe { _mm256_storeu_si256(target[..32].as_mut_ptr().cast::<__m256i>(), bytes) };
}

/// Loads the 16 bytes of a table into both halves.
#[inline]
#[target_feature(enable = "avx2")]
fn broadcast(table: &[u8; 16]) -> __m256i {
    // SAFETY: The `table` is 16 bytes. The load is unaligned.
    _mm256_broadcastsi128_si256(unsafe { _mm_loadu_si128(table.as_ptr().cast::<__m128i>()) })
}

/// Splits 32 bytes into their low and high halves.
#[inline]
#[target_feature(enable = "avx2")]
fn split(bytes: __m256i) -> [__m128i; 2] {
    [
        _mm256_castsi256_si128(bytes),
        _mm256_extracti128_si256::<1>(bytes),
    ]
}

/// Gathers the top bits of the 32 lanes of a mask.
#[inline]
#[target_feature(enable = "avx2")]
fn lane_bits(mask: __m256i) -> u32 {
    _mm256_movemask_epi8(mask) as u32
}

/// Checks which of 32 chars are a given char, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "avx2")]
fn equals(chars: __m256i, c: u8) -> __m256i {
    _mm256_cmpeq_epi8(chars, _mm256_set1_epi8(c as i8))
}

/// Selects the bytes of `a` where the `mask` is set and the bytes of `b` elsewhere.
#[inline]
#[target_feature(enable = "avx2")]
fn select(mask: __m256i, a: __m256i, b: __m256i) -> __m256i {
    _mm256_or_si256(_mm256_and_si256(mask, a), _mm256_andnot_si256(mask, b))
}

/// Xors the lanes of 32 chars that are a given char.
#[inline]
#[target_feature(enable = "avx2")]
fn replace(chars: __m256i, from: u8, xor: __m256i) -> __m256i {
    _mm256_xor_si256(chars, _mm256_and_si256(equals(chars, from), xor))
}

/// Checks which of 32 chars are not in a class, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "avx2")]
fn needs(classes: Classes, chars: __m256i) -> __m256i {
    let nibble: __m256i = _mm256_set1_epi8(0x0F);
    let low: __m256i = _mm256_and_si256(chars, nibble);
    let high: __m256i = _mm256_and_si256(_mm256_srli_epi16::<4>(chars), nibble);
    let low_bits: __m256i = _mm256_shuffle_epi8(classes.pass_bits, low);
    let bits: __m256i = _mm256_and_si256(low_bits, _mm256_shuffle_epi8(classes.high_bits, high));
    _mm256_cmpeq_epi8(bits, _mm256_setzero_si256())
}

/// Gets how many bytes of the data it counted and how many of them are escaped.
///
/// # Note
/// - It counts 32 bytes at a time with AVX2.
#[inline]
pub(crate) fn count_blocks(percent: &Percent, data: &[u8]) -> (usize, usize) {
    if data.len() >= 64 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { count_blocks_avx2(percent, data) }
    } else {
        ssse3::count_blocks(percent, data)
    }
}

/// The AVX2 implementation of [count_blocks].
#[inline(never)]
#[target_feature(enable = "avx2")]
fn count_blocks_avx2(percent: &Percent, data: &[u8]) -> (usize, usize) {
    let classes: Classes = Classes::new(percent.pass_bits());
    let (blocks, rest): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    let mut count: usize = blocks
        .iter()
        .map(|block: &[u8; 64]| count_needs(classes, block))
        .sum();
    let (chunks, tail): (&[[u8; 32]], &[u8]) = rest.as_chunks::<32>();
    for chunk in chunks {
        count += lane_bits(needs(classes, load(chunk))).count_ones() as usize;
    }
    if !tail.is_empty() {
        let mask: u32 = lane_bits(needs(classes, load(&data[data.len() - 32..])));
        count += (mask >> (32 - tail.len())).count_ones() as usize;
    }
    (data.len(), count)
}

/// Counts the chars of a block that are escaped.
#[inline]
#[target_feature(enable = "avx2")]
fn count_needs(classes: Classes, block: &[u8; 64]) -> usize {
    let low: u64 = lane_bits(needs(classes, load(block))) as u64;
    let high: u64 = lane_bits(needs(classes, load(&block[32..]))) as u64;
    (low | (high << 32)).count_ones() as usize
}

/// Encodes the start of the data and gets how many bytes it encoded and how many it wrote.
///
/// # Note
/// - It encodes 32 bytes at a time with AVX2.
/// - The `target` must hold at least the encoded length.
#[inline]
pub(crate) fn encode_blocks(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    if data.len() >= 32 && target.len() >= ENCODE_BLOCK_WRITE && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { encode_blocks_avx2(percent, data, target) }
    } else {
        ssse3::encode_blocks(percent, data, target)
    }
}

/// The AVX2 implementation of [encode_blocks].
///
/// # Note
/// - Each byte is encoded on its own. So the rest after the full blocks is encoded with SSSE3.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn encode_blocks_avx2(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    // The encoding of a form config is its own code. So the other configs don't replace the spaces.
    let (encoded, written): (usize, usize) = if percent.is_form() {
        Encoding::<true>::new(percent).encode(data, target)
    } else {
        Encoding::<false>::new(percent).encode(data, target)
    };
    let (rest, rest_written): (usize, usize) =
        ssse3::encode_blocks_ssse3(percent, &data[encoded..], &mut target[written..]);
    (encoded + rest, written + rest_written)
}

impl<const FORM: bool> Encoding<FORM> {
    //! Encoding

    /// Encodes the full 32-byte blocks and gets how many bytes it encoded and how many it wrote.
    ///
    /// # Note
    /// - It stops when the `target` has no room for the extra bytes of the shuffles.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        let (mut start, mut t): (usize, usize) = (0, 0);
        while start + 32 <= data.len() && target.len() - t >= ENCODE_BLOCK_WRITE {
            t += self.encode_block(load(&data[start..]), &mut target[t..]);
            start += 32;
        }
        (start, t)
    }

    /// Encodes 32 bytes and gets the encoded length.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn encode_block(&self, bytes: __m256i, target: &mut [MaybeUninit<u8>]) -> usize {
        let needs: __m256i = needs(self.classes, bytes);
        let bits: u32 = lane_bits(needs);
        if bits == 0 {
            store(target, self.plain_chars(bytes));
            return 32;
        }
        let mut len: usize = 0;
        for (half, mask) in self.halves(needs, bytes).iter().zip(bits.to_le_bytes()) {
            len += half.encode(mask, &mut target[len..]);
        }
        len
    }

    /// Gets the chars that 32 bytes are encoded as when they aren't escaped.
    ///
    /// # Note
    /// - They are the bytes themselves. A form config has a `+` for each space.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn plain_chars(&self, bytes: __m256i) -> __m256i {
        if FORM {
            replace(bytes, b' ', self.plus)
        } else {
            bytes
        }
    }

    /// Gets the chars of the 4 halves of 32 bytes.
    ///
    /// # Note
    /// - The `needs` mask has the escaped bytes. Their 1st char is a `%`.
    /// - The 1st char of any other byte is the byte itself. Or it's a `+` for a space with a form
    ///   config.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn halves(&self, needs: __m256i, bytes: __m256i) -> [Half; 4] {
        let first: __m256i = select(needs, _mm256_set1_epi8(b'%' as i8), self.plain_chars(bytes));
        let nibble: __m256i = _mm256_set1_epi8(0x0F);
        let high: __m256i = _mm256_shuffle_epi8(
            self.chars,
            _mm256_and_si256(_mm256_srli_epi16::<4>(bytes), nibble),
        );
        let low: __m256i = _mm256_shuffle_epi8(self.chars, _mm256_and_si256(bytes, nibble));
        // The unpacks and the shift work in each 16-byte lane. So each lane has 2 halves.
        let [first_pairs, second_pairs]: [[__m128i; 2]; 2] = [
            split(_mm256_unpacklo_epi8(first, high)),
            split(_mm256_unpackhi_epi8(first, high)),
        ];
        let [first_low, second_low]: [[__m128i; 2]; 2] =
            [split(low), split(_mm256_srli_si256::<8>(low))];
        [
            Half::new(first_pairs[0], first_low[0]),
            Half::new(second_pairs[0], second_low[0]),
            Half::new(first_pairs[1], first_low[1]),
            Half::new(second_pairs[1], second_low[1]),
        ]
    }
}

/// Checks which of 32 values are at most a maximum, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "avx2")]
fn at_most(values: __m256i, max: u8) -> __m256i {
    _mm256_cmpeq_epi8(_mm256_min_epu8(values, _mm256_set1_epi8(max as i8)), values)
}

/// Checks if each of 32 chars is a digit, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "avx2")]
fn is_digit(chars: __m256i) -> __m256i {
    at_most(_mm256_sub_epi8(chars, _mm256_set1_epi8(b'0' as i8)), 9)
}

/// Checks if each of 32 chars is a hex char in either case, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "avx2")]
fn is_hex(chars: __m256i) -> __m256i {
    let lower: __m256i = _mm256_or_si256(chars, _mm256_set1_epi8(0x20));
    let letter: __m256i = at_most(_mm256_sub_epi8(lower, _mm256_set1_epi8(b'a' as i8)), 5);
    _mm256_or_si256(is_digit(chars), letter)
}

/// Checks if each of 32 chars is a hex char in the case of a config, as `0xFF` lanes.
///
/// # Note
/// - The `letter` is the hex letter A in that case, in every lane.
#[inline]
#[target_feature(enable = "avx2")]
fn is_canonical_hex(chars: __m256i, letter: __m256i) -> __m256i {
    _mm256_or_si256(is_digit(chars), at_most(_mm256_sub_epi8(chars, letter), 5))
}

/// Gets the values of 32 hex chars.
///
/// # Note
/// - It gets them like [Hex::decode_byte](crate::hex::Hex::decode_byte).
/// - The value of a letter is its low nibble plus 9. A letter has the `0x40` bit.
#[inline]
#[target_feature(enable = "avx2")]
fn hex_values(chars: __m256i) -> __m256i {
    let letter: __m256i = equals(_mm256_and_si256(chars, _mm256_set1_epi8(0x40)), 0x40);
    let nine: __m256i = _mm256_and_si256(letter, _mm256_set1_epi8(9));
    _mm256_add_epi8(_mm256_and_si256(chars, _mm256_set1_epi8(0x0F)), nine)
}

/// Decodes the bytes of the escapes of a window.
#[inline]
#[target_feature(enable = "avx2")]
fn escaped_bytes(window: Window) -> __m256i {
    // The shift is of 16-bit lanes. So the bits shifted into the next byte are cleared.
    let high: __m256i = _mm256_slli_epi16::<4>(hex_values(window.next));
    let high: __m256i = _mm256_and_si256(high, _mm256_set1_epi8(0xF0u8 as i8));
    _mm256_or_si256(
        high,
        _mm256_and_si256(hex_values(window.after_next), _mm256_set1_epi8(0x0F)),
    )
}

/// Checks which chars of a window start an escape, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "avx2")]
fn escapes(window: Window) -> __m256i {
    let hex: __m256i = _mm256_and_si256(is_hex(window.next), is_hex(window.after_next));
    _mm256_and_si256(equals(window.chars, b'%'), hex)
}

/// Gets how many bytes of the data it counted and how many escapes start in them.
///
/// # Note
/// - It counts 32 chars at a time with AVX2.
#[inline]
pub(crate) fn count_escape_blocks(data: &[u8]) -> (usize, usize) {
    if data.len() >= 34 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { count_escape_blocks_avx2(data) }
    } else {
        ssse3::count_escape_blocks(data)
    }
}

/// The AVX2 implementation of [count_escape_blocks].
///
/// # Note
/// - An escape is found by its `%` and the 2 chars after it.
/// - The rest after the blocks is also counted with AVX2, over the last 34 chars.
/// - Those chars overlap the blocks. So the lanes that are already counted are skipped.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn count_escape_blocks_avx2(data: &[u8]) -> (usize, usize) {
    let (mut start, mut count): (usize, usize) = (0, 0);
    while start + 34 <= data.len() {
        count += lane_bits(escapes(Window::new(&data[start..]))).count_ones() as usize;
        start += 32;
    }
    if start + 2 < data.len() {
        let last: usize = data.len() - 34;
        let mask: u32 = lane_bits(escapes(Window::new(&data[last..])));
        count += (mask >> (start - last)).count_ones() as usize;
    }
    (data.len(), count)
}

/// Decodes the start of the data and gets how many chars it decoded and how many bytes it wrote.
///
/// # Note
/// - It decodes 32 chars at a time with AVX2.
/// - The `target` must hold at least the decoded length.
#[inline]
pub(crate) fn decode_blocks(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    if data.len() >= 34 && target.len() >= DECODE_BLOCK_WRITE && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { decode_blocks_avx2(percent, data, target) }
    } else {
        ssse3::decode_blocks(percent, data, target)
    }
}

/// The AVX2 implementation of [decode_blocks].
///
/// # Note
/// - The rest after the full blocks is decoded with SSSE3.
/// - It starts after the hex chars of the escape at the end of the blocks.
#[inline(never)]
#[target_feature(enable = "avx2")]
fn decode_blocks_avx2(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    // The decoding of a form config is its own code.
    // So the other configs don't replace the `+` chars.
    let (decoded, written, carry): (usize, usize, u32) = if percent.is_form() {
        Decoding::<true>::new(percent).decode(data, target)
    } else {
        Decoding::<false>::new(percent).decode(data, target)
    };
    // The `carry` has a bit for each hex char at the start of the rest.
    // The escape before it decoded those chars.
    let rest_start: usize = decoded + carry.count_ones() as usize;
    let (rest_decoded, rest_written): (usize, usize) =
        ssse3::decode_blocks_ssse3(percent, &data[rest_start..], &mut target[written..]);
    (rest_start + rest_decoded, written + rest_written)
}

impl<const FORM: bool> Decoding<FORM> {
    //! Decoding

    /// Decodes the full blocks and gets how many bytes it decoded, how many it wrote and the carry.
    ///
    /// # Note
    /// - It stops when the `target` has no room for the extra bytes of the shuffles.
    /// - The blocks are 32 bytes. Each block has the 2 chars after it.
    /// - The carry is for the next block.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn decode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize, u32) {
        let (mut start, mut t, mut carry): (usize, usize, u32) = (0, 0, 0);
        while start + 34 <= data.len() && target.len() - t >= DECODE_BLOCK_WRITE {
            let len: usize;
            (len, carry) = self.decode_block(&data[start..], carry, &mut target[t..]);
            (start, t) = (start + 32, t + len);
        }
        (start, t, carry)
    }

    /// Decodes the first 32 chars of the data and gets the decoded length and the next carry.
    ///
    /// # Note
    /// - It skips the hex chars of the `carry` from the last block.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn decode_block(
        &self,
        data: &[u8],
        carry: u32,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let chars: __m256i = load(data);
        let percents: __m256i = equals(chars, b'%');
        let plain: __m256i = if FORM {
            replace(chars, b'+', self.plus)
        } else {
            chars
        };
        if carry == 0 && lane_bits(percents) == 0 {
            store(target, plain);
            return (32, 0);
        }
        let window: Window = Window {
            chars,
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        };
        let hex: __m256i = _mm256_and_si256(is_hex(window.next), is_hex(window.after_next));
        let escapes: __m256i = _mm256_and_si256(percents, hex);
        let values: __m256i = select(escapes, escaped_bytes(window), plain);
        let escape_bits: u64 = lane_bits(escapes) as u64;
        // The 2 hex chars of each escape are dropped. They can be in the next block.
        let drops: u64 = (escape_bits << 1) | (escape_bits << 2) | carry as u64;
        let keep: u32 = !drops as u32;
        let lanes: [__m128i; 2] = split(values);
        let mut len: usize = 0;
        for (i, mask) in keep.to_le_bytes().into_iter().enumerate() {
            let offset: u8 = (i % 2 * 8) as u8;
            len += ssse3::decode_half(lanes[i / 2], mask, offset, &mut target[len..]);
        }
        (len, (drops >> 32) as u32)
    }
}

/// Checks if the start of the data is valid and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a char is invalid.
/// - It checks 32 chars at a time with AVX2.
#[inline]
pub(crate) fn valid_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    if data.len() >= 34 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { check_blocks_avx2(percent, data, false) }
    } else {
        ssse3::valid_blocks(percent, data)
    }
}

/// Checks if the start of the data is canonical and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a char is not canonical.
/// - It checks 32 chars at a time with AVX2.
#[inline]
pub(crate) fn canonical_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    if data.len() >= 34 && has_avx2() {
        // SAFETY: The CPU supports AVX2.
        unsafe { check_blocks_avx2(percent, data, true) }
    } else {
        ssse3::canonical_blocks(percent, data)
    }
}

/// The AVX2 implementation of [valid_blocks] and [canonical_blocks].
#[inline(never)]
#[target_feature(enable = "avx2")]
fn check_blocks_avx2(percent: &Percent, data: &[u8], canonical: bool) -> Option<usize> {
    let checks: Checks = Checks::new(percent, canonical);
    let mut start: usize = 0;
    while start + 34 <= data.len() {
        if !checks.is_valid_block(&data[start..]) {
            return None;
        }
        start += 32;
    }
    if start + 2 < data.len() && !checks.is_valid_block(&data[data.len() - 34..]) {
        return None;
    }
    Some(data.len() - 2)
}

impl Checks {
    //! Checks

    /// Checks if every char in the first 32 bytes of the data is valid.
    ///
    /// # Note
    /// - Canonical checks also check if every char is canonical.
    /// - A char that is not valid as itself must be the `%` of an escape.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn is_valid_block(&self, data: &[u8]) -> bool {
        let chars: __m256i = load(data);
        let invalid: __m256i = needs(self.valid, chars);
        if lane_bits(invalid) == 0 {
            return true;
        }
        let window: Window = Window {
            chars,
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        };
        let escapes: __m256i = if self.canonical {
            self.canonical_escapes(window)
        } else {
            escapes(window)
        };
        lane_bits(_mm256_andnot_si256(escapes, invalid)) == 0
    }

    /// Checks which chars of a window start a canonical escape, as `0xFF` lanes.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn canonical_escapes(&self, window: Window) -> __m256i {
        let hex: __m256i = _mm256_and_si256(
            is_canonical_hex(window.next, self.letter),
            is_canonical_hex(window.after_next, self.letter),
        );
        // A canonical escape is of a byte that the config escapes.
        let needs: __m256i = needs(self.pass, escaped_bytes(window));
        _mm256_and_si256(_mm256_and_si256(equals(window.chars, b'%'), hex), needs)
    }
}
