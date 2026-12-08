use crate::data::percent::simd::padding::{copy_data, padded, tail_len};
use crate::data::percent::simd::tables::{DECODE_SHUFFLES, ENCODE_SHUFFLES, HIGH_NIBBLE_BITS};
use crate::data::util::{copy_short, has_ssse3};
use crate::percent::Percent;
#[cfg(target_arch = "x86")]
use core::arch::x86::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8, _mm_loadl_epi64,
    _mm_loadu_si128, _mm_min_epu8, _mm_movemask_epi8, _mm_or_si128, _mm_set1_epi8,
    _mm_setzero_si128, _mm_shuffle_epi8, _mm_slli_epi16, _mm_srli_epi16, _mm_srli_si128,
    _mm_storel_epi64, _mm_storeu_si128, _mm_sub_epi8, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
    _mm_xor_si128,
};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_and_si128, _mm_andnot_si128, _mm_cmpeq_epi8, _mm_loadl_epi64,
    _mm_loadu_si128, _mm_min_epu8, _mm_movemask_epi8, _mm_or_si128, _mm_set1_epi8,
    _mm_setzero_si128, _mm_shuffle_epi8, _mm_slli_epi16, _mm_srli_epi16, _mm_srli_si128,
    _mm_storel_epi64, _mm_storeu_si128, _mm_sub_epi8, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
    _mm_xor_si128,
};
use core::mem::MaybeUninit;

/// An upper bound of the `target` bytes the encoding of a block writes, with the extra bytes of its shuffles.
const ENCODE_BLOCK_WRITE: usize = 64;

/// The most `target` bytes the decoding of a block writes, with the extra bytes of its shuffles.
const DECODE_BLOCK_WRITE: usize = 16;

/// Loads 16 bytes from the start of the `data`.
#[inline]
#[target_feature(enable = "ssse3")]
fn load(data: &[u8]) -> __m128i {
    // SAFETY: The slice is 16 bytes, which the index checks, & the load is unaligned.
    unsafe { _mm_loadu_si128(data[..16].as_ptr().cast::<__m128i>()) }
}

/// Stores the 16 `bytes` at the start of the `target`.
#[inline]
#[target_feature(enable = "ssse3")]
fn store(target: &mut [MaybeUninit<u8>], bytes: __m128i) {
    // SAFETY: The slice is 16 bytes, which the index checks, & the store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Gathers the top bits of the 16 lanes of the `mask` into the low 16 bits.
#[inline]
#[target_feature(enable = "ssse3")]
fn lane_bits(mask: __m128i) -> u32 {
    _mm_movemask_epi8(mask) as u32
}

/// Checks which of the 16 `chars` are `0xFF` lanes with the bits of the `c` char.
#[inline]
#[target_feature(enable = "ssse3")]
fn equals(chars: __m128i, c: u8) -> __m128i {
    _mm_cmpeq_epi8(chars, _mm_set1_epi8(c as i8))
}

/// Selects the lanes of `a` where the `mask` is `0xFF`, & the lanes of `b` elsewhere.
#[inline]
#[target_feature(enable = "ssse3")]
fn select(mask: __m128i, a: __m128i, b: __m128i) -> __m128i {
    _mm_or_si128(_mm_and_si128(mask, a), _mm_andnot_si128(mask, b))
}

/// The bits to check if chars are in a class, like the chars that are not encoded with a config.
#[derive(Copy, Clone)]
struct Classes {
    pass_bits: __m128i,
    high_bits: __m128i,
}

/// Loads the `Classes` of the `pass_bits`, which have the bit of the high nibble of each char in the class, by low nibble.
#[inline]
#[target_feature(enable = "ssse3")]
fn classes(pass_bits: &[u8; 16]) -> Classes {
    Classes {
        pass_bits: load(pass_bits),
        high_bits: load(&HIGH_NIBBLE_BITS),
    }
}

/// Xors the lanes of the 16 `chars` that are the `from` char with the `xor` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn replace(chars: __m128i, from: u8, xor: __m128i) -> __m128i {
    _mm_xor_si128(chars, _mm_and_si128(equals(chars, from), xor))
}

/// Checks which of the 16 `chars` are not in the class, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn needs(classes: Classes, chars: __m128i) -> __m128i {
    let nibble: __m128i = _mm_set1_epi8(0x0F);
    let low: __m128i = _mm_and_si128(chars, nibble);
    let high: __m128i = _mm_and_si128(_mm_srli_epi16::<4>(chars), nibble);
    let low_bits: __m128i = _mm_shuffle_epi8(classes.pass_bits, low);
    let bits: __m128i = _mm_and_si128(low_bits, _mm_shuffle_epi8(classes.high_bits, high));
    _mm_cmpeq_epi8(bits, _mm_setzero_si128())
}

/// Counts the bytes of the `data` that need encoding with the `percent` config.
///
/// Returns the number of `data` bytes counted & the number of them that need encoding.
#[inline]
pub(crate) fn count_blocks(percent: &Percent, data: &[u8]) -> (usize, usize) {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { count_blocks_ssse3(percent, data) }
    } else {
        (0, 0)
    }
}

/// The `count_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn count_blocks_ssse3(percent: &Percent, data: &[u8]) -> (usize, usize) {
    let classes: Classes = classes(percent.pass_bits());
    let (blocks, tail): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    let tail: [u8; 64] = padded(tail);
    // The pad bytes are never encoded, so they're not counted.
    let count: usize = blocks
        .iter()
        .chain([&tail])
        .map(|block| count_needs(classes, block))
        .sum();
    (data.len(), count)
}

/// Counts the chars of the `block` that need encoding.
#[inline]
#[target_feature(enable = "ssse3")]
fn count_needs(classes: Classes, block: &[u8; 64]) -> usize {
    let bits: u64 = [0, 16, 32, 48].iter().fold(0, |bits, i| {
        bits | ((lane_bits(needs(classes, load(&block[*i..]))) as u64) << i)
    });
    bits.count_ones() as usize
}

/// Encodes the `data` into the `target` with the `percent` config.
///
/// Returns the number of `data` bytes encoded & the number of `target` bytes written.
///
/// # Note
/// - The `target` must hold at least the encoded length.
#[inline]
pub(crate) fn encode_blocks(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { encode_blocks_ssse3(percent, data, target) }
    } else {
        (0, 0)
    }
}

/// The `encode_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn encode_blocks_ssse3(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    // The encoding of a form config is its own code, so the other configs don't replace the spaces.
    if percent.is_form() {
        Encoding::<true>::new(percent).encode(data, target)
    } else {
        Encoding::<false>::new(percent).encode(data, target)
    }
}

/// The vectors to encode blocks with a config, which is a `FORM` config or not.
#[derive(Copy, Clone)]
struct Encoding<const FORM: bool> {
    classes: Classes,
    copies: Classes,
    chars: __m128i,
    plus: __m128i,
}

impl<const FORM: bool> Encoding<FORM> {
    //! Construction

    /// Creates the encoding of the `percent` config.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn new(percent: &Percent) -> Self {
        let pass: Classes = classes(percent.pass_bits());
        let valid: Classes = classes(percent.valid_bits());
        Self {
            classes: pass,
            // The chars encoded as themselves don't need encoding & are valid, which leaves out the space & the `+` in form.
            copies: Classes {
                pass_bits: _mm_and_si128(pass.pass_bits, valid.pass_bits),
                ..pass
            },
            chars: load(percent.hex().chars()),
            plus: _mm_set1_epi8(percent.plus_xor() as i8),
        }
    }
}

impl<const FORM: bool> Encoding<FORM> {
    //! Encoding

    /// Encodes the `data` into the `target`.
    ///
    /// Returns the number of `data` bytes encoded & the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        let (encoded, written): (usize, usize) = self.encode_full_blocks(data, target);
        let tail: usize = self.encode_tail(&data[encoded..], &mut target[written..]);
        (data.len(), written + tail)
    }

    /// Encodes the full 16-byte blocks of the `data` into the `target`, while it has room for the extra bytes of the shuffles.
    ///
    /// Returns the number of `data` bytes encoded & the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_full_blocks(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        let (mut start, mut t): (usize, usize) = (0, 0);
        while start + 16 <= data.len() && target.len() - t >= ENCODE_BLOCK_WRITE {
            t += self.encode_block(load(&data[start..]), &mut target[t..]);
            start += 16;
        }
        (start, t)
    }

    /// Encodes the `tail` of the data into the `target`, as padded blocks.
    ///
    /// Returns the number of `target` bytes written.
    ///
    /// # Note
    /// - The full blocks leave fewer than `ENCODE_BLOCK_WRITE` bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
        let blocks: [u8; 64] = padded(tail);
        // A tail encoded as itself is copied, which is faster for short data.
        if count_needs(self.copies, &blocks) == 0 {
            copy_data(tail, &mut target[..tail.len()]);
            return tail.len();
        }

        let mut t: usize = 0;
        for start in (0..tail.len()).step_by(16) {
            let lanes: usize = (tail.len() - start).min(16);
            t += self.encode_partial_block(load(&blocks[start..]), lanes, &mut target[t..]);
        }
        t
    }

    /// Encodes the 16 `bytes` into the `target`.
    ///
    /// Returns the length of the encoded bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_block(&self, bytes: __m128i, target: &mut [MaybeUninit<u8>]) -> usize {
        let needs: __m128i = needs(self.classes, bytes);
        let halves: [Half; 2] = self.halves(needs, bytes);
        let bits: u32 = lane_bits(needs);
        let len: usize = halves[0].encode(bits as u8, target);
        len + halves[1].encode((bits >> 8) as u8, &mut target[len..])
    }

    /// Encodes the first `lanes` of the 16 `bytes` into the `target`, through a buffer with room for the extra bytes of the shuffles.
    ///
    /// Returns the length of the encoded lanes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_partial_block(
        &self,
        bytes: __m128i,
        lanes: usize,
        target: &mut [MaybeUninit<u8>],
    ) -> usize {
        let needs: __m128i = needs(self.classes, bytes);
        let halves: [Half; 2] = self.halves(needs, bytes);
        let bits: u32 = lane_bits(needs);
        // The halves are written at fixed offsets, so they're read back without waiting for their lengths.
        let mut buffer: [MaybeUninit<u8>; 64] = [MaybeUninit::uninit(); 64];
        let first: usize = halves[0].encode(bits as u8, &mut buffer);
        let second: usize = halves[1].encode((bits >> 8) as u8, &mut buffer[32..]);
        // Each pad lane is encoded as one char at the end of its half.
        let first: usize = first - (8 - lanes.min(8));
        let second: usize = second - (16 - lanes.max(8));
        copy_short(&buffer[..first], &mut target[..first]);
        copy_short(&buffer[32..32 + second], &mut target[first..first + second]);
        first + second
    }

    /// Gets the chars of the 16 `bytes` that don't need encoding as `%XX`: the bytes, or a `+` for a space in form.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn plain_chars(&self, bytes: __m128i) -> __m128i {
        if FORM {
            replace(bytes, b' ', self.plus)
        } else {
            bytes
        }
    }

    /// Gets the chars of the 2 halves of the 16 `bytes`, where the 1st char of the bytes that `needs` encoding is a `%`.
    ///
    /// # Note
    /// - The 1st char of the other bytes is the byte, or a `+` for a space in form.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn halves(&self, needs: __m128i, bytes: __m128i) -> [Half; 2] {
        let first: __m128i = select(needs, _mm_set1_epi8(b'%' as i8), self.plain_chars(bytes));
        let nibble: __m128i = _mm_set1_epi8(0x0F);
        let high: __m128i = _mm_shuffle_epi8(
            self.chars,
            _mm_and_si128(_mm_srli_epi16::<4>(bytes), nibble),
        );
        let low: __m128i = _mm_shuffle_epi8(self.chars, _mm_and_si128(bytes, nibble));
        [
            Half {
                pairs: _mm_unpacklo_epi8(first, high),
                low,
            },
            Half {
                pairs: _mm_unpackhi_epi8(first, high),
                low: _mm_srli_si128::<8>(low),
            },
        ]
    }
}

/// The chars of 8 lanes for encoding.
#[derive(Copy, Clone)]
struct Half {
    pairs: __m128i,
    low: __m128i,
}

impl Half {
    //! Encoding

    /// Writes the chars into the `target`, by the `mask` of the lanes that need encoding.
    ///
    /// Returns the length of the encoded lanes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode(&self, mask: u8, target: &mut [MaybeUninit<u8>]) -> usize {
        let shuffle: &[u8; 32] = &ENCODE_SHUFFLES[mask as usize];
        store(target, self.shuffle(load(shuffle)));
        store(&mut target[16..], self.shuffle(load(&shuffle[16..])));
        8 + 2 * mask.count_ones() as usize
    }

    /// Picks the chars of the `indices`, from the `pairs` without the top bit & from the `low` chars with it.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn shuffle(&self, indices: __m128i) -> __m128i {
        let low_indices: __m128i = _mm_xor_si128(indices, _mm_set1_epi8(0x80u8 as i8));
        let low: __m128i = _mm_shuffle_epi8(self.low, low_indices);
        _mm_or_si128(_mm_shuffle_epi8(self.pairs, indices), low)
    }
}

/// The 16 chars of a block, the 16 chars after each of them & the 16 chars after those.
#[derive(Copy, Clone)]
struct Window {
    chars: __m128i,
    next: __m128i,
    after_next: __m128i,
}

/// Loads the `Window` at the start of the `data`.
///
/// # Note
/// - The `data` must have at least 18 bytes.
#[inline]
#[target_feature(enable = "ssse3")]
fn window(data: &[u8]) -> Window {
    Window {
        chars: load(data),
        next: load(&data[1..]),
        after_next: load(&data[2..]),
    }
}

/// Checks which of the 16 `values` are at most the `max`, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn at_most(values: __m128i, max: u8) -> __m128i {
    _mm_cmpeq_epi8(_mm_min_epu8(values, _mm_set1_epi8(max as i8)), values)
}

/// Checks which of the 16 `chars` are digits, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn is_digit(chars: __m128i) -> __m128i {
    at_most(_mm_sub_epi8(chars, _mm_set1_epi8(b'0' as i8)), 9)
}

/// Checks which of the 16 `chars` are hex chars in either case, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn is_hex(chars: __m128i) -> __m128i {
    let lower: __m128i = _mm_or_si128(chars, _mm_set1_epi8(0x20));
    let letter: __m128i = at_most(_mm_sub_epi8(lower, _mm_set1_epi8(b'a' as i8)), 5);
    _mm_or_si128(is_digit(chars), letter)
}

/// Checks which of the 16 `chars` are hex chars in the case of the `letter` A, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn is_canonical_hex(chars: __m128i, letter: __m128i) -> __m128i {
    _mm_or_si128(is_digit(chars), at_most(_mm_sub_epi8(chars, letter), 5))
}

/// Gets the values of the 16 hex `chars`, like `Hex::decode_byte` gets them.
///
/// # Note
/// - The value of a letter is its low nibble plus 9, & a letter has the `0x40` bit.
#[inline]
#[target_feature(enable = "ssse3")]
fn hex_values(chars: __m128i) -> __m128i {
    let letter: __m128i = equals(_mm_and_si128(chars, _mm_set1_epi8(0x40)), 0x40);
    let nine: __m128i = _mm_and_si128(letter, _mm_set1_epi8(9));
    _mm_add_epi8(_mm_and_si128(chars, _mm_set1_epi8(0x0F)), nine)
}

/// Decodes the bytes of the escapes of the `window`.
#[inline]
#[target_feature(enable = "ssse3")]
fn escaped_bytes(window: Window) -> __m128i {
    // The shift is of 16-bit lanes, so the bits shifted into the next byte are cleared.
    let high: __m128i = _mm_slli_epi16::<4>(hex_values(window.next));
    let high: __m128i = _mm_and_si128(high, _mm_set1_epi8(0xF0u8 as i8));
    _mm_or_si128(
        high,
        _mm_and_si128(hex_values(window.after_next), _mm_set1_epi8(0x0F)),
    )
}

/// Checks which chars of the `window` start an escape, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn escapes(window: Window) -> __m128i {
    let hex: __m128i = _mm_and_si128(is_hex(window.next), is_hex(window.after_next));
    _mm_and_si128(equals(window.chars, b'%'), hex)
}

/// Counts the escapes in the `data`.
///
/// Returns the number of `data` bytes counted & the number of escapes in them.
#[inline]
pub(crate) fn count_escape_blocks(data: &[u8]) -> (usize, usize) {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { count_escape_blocks_ssse3(data) }
    } else {
        (0, 0)
    }
}

/// The `count_escape_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn count_escape_blocks_ssse3(data: &[u8]) -> (usize, usize) {
    let (counted, count): (usize, usize) = count_full_escape_blocks(data);
    let tail: [u8; 34] = padded(&data[counted..]);
    let tail_count: usize = count_full_escape_blocks(&tail[..tail_len(data, counted)]).1;
    (data.len(), count + tail_count)
}

/// Counts the escapes in the full 16-byte blocks of the `data`, which have the 2 chars after them.
///
/// Returns the number of `data` bytes counted & the number of escapes in them.
#[inline]
#[target_feature(enable = "ssse3")]
fn count_full_escape_blocks(data: &[u8]) -> (usize, usize) {
    let (mut start, mut count): (usize, usize) = (0, 0);
    while start + 18 <= data.len() {
        count += lane_bits(escapes(window(&data[start..]))).count_ones() as usize;
        start += 16;
    }
    (start, count)
}

/// Decodes the `data` into the `target` with the `percent` config.
///
/// Returns the number of `data` bytes decoded & the number of `target` bytes written.
///
/// # Note
/// - The `target` must hold at least the decoded length.
#[inline]
pub(crate) fn decode_blocks(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { decode_blocks_ssse3(percent, data, target) }
    } else {
        (0, 0)
    }
}

/// The `decode_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn decode_blocks_ssse3(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    // The decoding of a form config is its own code, so the other configs don't replace the `+` chars.
    if percent.is_form() {
        Decoding::<true>::new(percent).decode(data, target)
    } else {
        Decoding::<false>::new(percent).decode(data, target)
    }
}

/// The vectors to decode blocks with a config, which is a `FORM` config or not.
#[derive(Copy, Clone)]
struct Decoding<const FORM: bool> {
    plus: __m128i,
}

impl<const FORM: bool> Decoding<FORM> {
    //! Construction

    /// Creates the decoding of the `percent` config.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn new(percent: &Percent) -> Self {
        Self {
            plus: _mm_set1_epi8(percent.plus_xor() as i8),
        }
    }
}

impl<const FORM: bool> Decoding<FORM> {
    //! Decoding

    /// Decodes the `data` into the `target`.
    ///
    /// Returns the number of `data` bytes decoded & the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        let (decoded, written, carry): (usize, usize, u32) = self.decode_full_blocks(data, target);
        // The `carry` has a bit for each hex char at the start of the tail, which the escape before it decoded.
        let tail: &[u8] = &data[decoded + carry.count_ones() as usize..];
        let tail: usize = self.decode_tail(tail, &mut target[written..]);
        (data.len(), written + tail)
    }

    /// Decodes the full 16-byte blocks of the `data` into the `target`, while it has room for the extra bytes of the shuffles.
    ///
    /// Returns the number of `data` bytes decoded, the number of `target` bytes written & the carry for the next block.
    ///
    /// # Note
    /// - Each block has the 2 chars after it, which can end its escapes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_full_blocks(
        &self,
        data: &[u8],
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, usize, u32) {
        let (mut start, mut t, mut carry): (usize, usize, u32) = (0, 0, 0);
        while start + 18 <= data.len() && target.len() - t >= DECODE_BLOCK_WRITE {
            let len: usize;
            (len, carry) = self.decode_block(window(&data[start..]), carry, &mut target[t..]);
            (start, t) = (start + 16, t + len);
        }
        (start, t, carry)
    }

    /// Decodes the `tail` of the data into the `target`, as padded blocks.
    ///
    /// Returns the number of `target` bytes written.
    ///
    /// # Note
    /// - The full blocks leave at most 48 bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
        let blocks: [u8; 50] = padded(tail);
        // A tail that decodes as itself is copied, which is faster for short data.
        if !self.has_special(&blocks) {
            copy_data(tail, &mut target[..tail.len()]);
            return tail.len();
        }

        let (mut t, mut carry): (usize, u32) = (0, 0);
        for start in (0..tail.len()).step_by(16) {
            let lanes: usize = (tail.len() - start).min(16);
            let window: Window = window(&blocks[start..]);
            let len: usize;
            (len, carry) = self.decode_partial_block(window, carry, lanes, &mut target[t..]);
            t += len;
        }
        t
    }

    /// Checks if the 48 chars of the `blocks` before the 2 chars after them have a `%`, or a `+` in form.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn has_special(&self, blocks: &[u8; 50]) -> bool {
        let specials: __m128i = [0, 16, 32].iter().fold(_mm_setzero_si128(), |specials, i| {
            let chars: __m128i = load(&blocks[*i..]);
            let specials: __m128i = _mm_or_si128(specials, equals(chars, b'%'));
            if FORM {
                _mm_or_si128(specials, equals(chars, b'+'))
            } else {
                specials
            }
        });
        lane_bits(specials) != 0
    }

    /// Decodes the chars of the `window` into the `target`, without the hex chars of the `carry` from the last block.
    ///
    /// Returns the length of the decoded chars & the carry for the next block.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_block(
        &self,
        window: Window,
        carry: u32,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let (values, keep, carry): (__m128i, u32, u32) = self.decoded_values(window, carry);
        let len: usize = decode_half(values, keep as u8, 0, target);
        let len: usize = len + decode_half(values, (keep >> 8) as u8, 8, &mut target[len..]);
        (len, carry)
    }

    /// Decodes the first `lanes` chars of the `window` into the `target`, through a buffer with room for the extra bytes of the shuffles.
    ///
    /// Returns the length of the decoded chars & the carry for the next block.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_partial_block(
        &self,
        window: Window,
        carry: u32,
        lanes: usize,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let (values, keep, carry): (__m128i, u32, u32) = self.decoded_values(window, carry);
        // The halves are written at fixed offsets, so they're read back without waiting for their lengths.
        let mut buffer: [MaybeUninit<u8>; 16] = [MaybeUninit::uninit(); 16];
        let first: usize = decode_half(values, keep as u8, 0, &mut buffer);
        let second: usize = decode_half(values, (keep >> 8) as u8, 8, &mut buffer[8..]);
        // Each pad lane is decoded as one byte at the end of its half.
        let first: usize = first - (8 - lanes.min(8));
        let second: usize = second - (16 - lanes.max(8));
        copy_short(&buffer[..first], &mut target[..first]);
        copy_short(&buffer[8..8 + second], &mut target[first..first + second]);
        (first + second, carry)
    }

    /// Decodes the chars of the `window`, without the hex chars of the `carry` from the last block.
    ///
    /// Returns the decoded values of the lanes, the bits of the kept lanes & the carry for the next block.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decoded_values(&self, window: Window, carry: u32) -> (__m128i, u32, u32) {
        let escapes: __m128i = escapes(window);
        let plain: __m128i = if FORM {
            replace(window.chars, b'+', self.plus)
        } else {
            window.chars
        };
        let values: __m128i = select(escapes, escaped_bytes(window), plain);
        let escape_bits: u32 = lane_bits(escapes);
        // The 2 hex chars after each escape are dropped, & they can be in the next block.
        let drops: u32 = (escape_bits << 1) | (escape_bits << 2) | carry;
        (values, !drops & 0xFFFF, drops >> 16)
    }
}

/// Writes the `values` of the 8 lanes from the `offset` into the `target`, by the `mask` of the kept lanes.
///
/// Returns the number of kept lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn decode_half(values: __m128i, mask: u8, offset: u8, target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: The shuffle is 8 bytes, & the load is unaligned.
    let shuffle: __m128i =
        unsafe { _mm_loadl_epi64(DECODE_SHUFFLES[mask as usize].as_ptr().cast::<__m128i>()) };
    let bytes: __m128i =
        _mm_shuffle_epi8(values, _mm_add_epi8(shuffle, _mm_set1_epi8(offset as i8)));
    // SAFETY: The slice is 8 bytes, which the index checks, & the store is unaligned.
    unsafe { _mm_storel_epi64(target[..8].as_mut_ptr().cast::<__m128i>(), bytes) };
    mask.count_ones() as usize
}

/// Checks if the `data` is valid with the `percent` config.
///
/// Returns the number of `data` bytes checked, or `None` if a char is invalid.
#[inline]
pub(crate) fn valid_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { check_blocks_ssse3(percent, data, false) }
    } else {
        Some(0)
    }
}

/// Checks if the `data` is canonical with the `percent` config.
///
/// Returns the number of `data` bytes checked, or `None` if a char is not canonical.
#[inline]
pub(crate) fn canonical_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { check_blocks_ssse3(percent, data, true) }
    } else {
        Some(0)
    }
}

/// The `valid_blocks` & `canonical_blocks` implementation, which needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn check_blocks_ssse3(percent: &Percent, data: &[u8], canonical: bool) -> Option<usize> {
    let checks: Checks = Checks::new(percent, canonical);
    let checked: usize = checks.check_full_blocks(data)?;
    let tail: [u8; 34] = padded(&data[checked..]);
    checks.check_full_blocks(&tail[..tail_len(data, checked)])?;
    Some(data.len())
}

/// The checks of the chars of blocks with a config.
#[derive(Copy, Clone)]
struct Checks {
    valid: Classes,
    pass: Classes,
    letter: __m128i,
    canonical: bool,
}

impl Checks {
    //! Construction

    /// Creates the checks of the `percent` config, which check if the chars are `canonical` or only valid.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn new(percent: &Percent, canonical: bool) -> Self {
        Self {
            valid: classes(percent.valid_bits()),
            pass: classes(percent.pass_bits()),
            letter: _mm_set1_epi8(percent.hex().chars()[10] as i8),
            canonical,
        }
    }
}

impl Checks {
    //! Checks

    /// Checks the full 16-byte blocks of the `data`, which have the 2 chars after them.
    ///
    /// Returns the number of `data` bytes checked, or `None` if a char fails the check.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn check_full_blocks(&self, data: &[u8]) -> Option<usize> {
        let mut start: usize = 0;
        while start + 18 <= data.len() {
            if !self.check(window(&data[start..])) {
                return None;
            }
            start += 16;
        }
        Some(start)
    }

    /// Checks if every char of the `window` is valid, or canonical for canonical checks.
    ///
    /// # Note
    /// - A char that is not valid as itself must be the `%` of an escape.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn check(&self, window: Window) -> bool {
        let escapes: __m128i = if self.canonical {
            self.canonical_escapes(window)
        } else {
            escapes(window)
        };
        let failed: __m128i = _mm_andnot_si128(escapes, needs(self.valid, window.chars));
        lane_bits(failed) == 0
    }

    /// Checks which chars of the `window` start a canonical escape, as `0xFF` lanes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn canonical_escapes(&self, window: Window) -> __m128i {
        let hex: __m128i = _mm_and_si128(
            is_canonical_hex(window.next, self.letter),
            is_canonical_hex(window.after_next, self.letter),
        );
        // An escape is canonical if its byte needs encoding.
        let needs: __m128i = needs(self.pass, escaped_bytes(window));
        _mm_and_si128(_mm_and_si128(equals(window.chars, b'%'), hex), needs)
    }
}
