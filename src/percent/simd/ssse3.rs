use crate::percent::Percent;
use crate::percent::simd::loops;
use crate::percent::simd::tables::{DECODE_SHUFFLES, ENCODE_SHUFFLES};
use crate::util::{HIGH_NIBBLE_BITS, has_ssse3};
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

/// The bits to check if chars are in a class. (ex: the chars that a config doesn't escape)
#[must_use]
#[derive(Copy, Clone)]
struct Classes {
    pass_bits: __m128i,
    high_bits: __m128i,
}

/// The vectors to encode blocks with a config.
///
/// # Note
/// - The `FORM` is `true` for a form config.
#[must_use]
#[derive(Copy, Clone)]
struct Encoding<const FORM: bool> {
    /// The chars that aren't escaped.
    classes: Classes,

    /// The 16 hex chars, indexed by value.
    chars: __m128i,

    /// The [Percent::plus_xor] in every lane.
    plus: __m128i,
}

/// The chars of 8 lanes for encoding.
#[must_use]
#[derive(Copy, Clone)]
pub(super) struct Half {
    pairs: __m128i,
    low: __m128i,
}

/// The 16 chars of a block, the 16 chars after each of them and the 16 chars after those.
#[must_use]
#[derive(Copy, Clone)]
struct Window {
    chars: __m128i,
    next: __m128i,
    after_next: __m128i,
}

/// The vectors to decode blocks with a config.
///
/// # Note
/// - The `FORM` is `true` for a form config.
#[must_use]
#[derive(Copy, Clone)]
struct Decoding<const FORM: bool> {
    /// The [Percent::plus_xor] in every lane.
    plus: __m128i,
}

/// The checks of the chars of blocks with a config.
#[must_use]
#[derive(Copy, Clone)]
struct Checks {
    /// The chars that are valid as themselves.
    valid: Classes,

    /// The chars that aren't escaped.
    pass: Classes,

    /// The hex letter A in the case of the config, in every lane.
    letter: __m128i,

    canonical: bool,
}

impl Classes {
    //! Construction

    /// Creates the [Classes].
    ///
    /// # Note
    /// - The `pass_bits` have the bit of the high nibble of each char in the class, by low nibble.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn new(pass_bits: &[u8; 16]) -> Self {
        Self {
            pass_bits: load(pass_bits),
            high_bits: load(&HIGH_NIBBLE_BITS),
        }
    }
}

impl<const FORM: bool> Encoding<FORM> {
    //! Construction

    /// Creates the [Encoding].
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn new(percent: &Percent) -> Self {
        Self {
            classes: Classes::new(percent.pass_bits()),
            chars: load(percent.hex().chars()),
            plus: _mm_set1_epi8(percent.plus_xor() as i8),
        }
    }
}

impl Half {
    //! Construction

    /// Creates the [Half].
    ///
    /// # Note
    /// - The `pairs` are the 1st and high hex chars of the lanes.
    /// - The low hex chars of the lanes are in the first 8 bytes of `low`.
    #[inline(always)]
    pub(super) fn new(pairs: __m128i, low: __m128i) -> Self {
        Self { pairs, low }
    }
}

impl Window {
    //! Construction

    /// Creates the [Window].
    ///
    /// # Note
    /// - The window is at the start of the `data`.
    /// - The `data` must have at least 18 bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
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
    #[target_feature(enable = "ssse3")]
    fn new(percent: &Percent) -> Self {
        Self {
            plus: _mm_set1_epi8(percent.plus_xor() as i8),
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
    #[target_feature(enable = "ssse3")]
    fn new(percent: &Percent, canonical: bool) -> Self {
        Self {
            valid: Classes::new(percent.valid_bits()),
            pass: Classes::new(percent.pass_bits()),
            letter: _mm_set1_epi8(percent.hex().chars()[10] as i8),
            canonical,
        }
    }
}

/// Loads 16 bytes from the start of the data.
#[inline]
#[target_feature(enable = "ssse3")]
fn load(data: &[u8]) -> __m128i {
    // SAFETY: The slice checks that there are 16 bytes. The load is unaligned.
    unsafe { _mm_loadu_si128(data[..16].as_ptr().cast::<__m128i>()) }
}

/// Stores 16 bytes at the start of the target.
#[inline]
#[target_feature(enable = "ssse3")]
fn store(target: &mut [MaybeUninit<u8>], bytes: __m128i) {
    // SAFETY: The slice checks that there are 16 bytes. The store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Gathers the top bits of the 16 lanes of a mask into the low 16 bits.
#[inline]
#[target_feature(enable = "ssse3")]
fn lane_bits(mask: __m128i) -> u32 {
    _mm_movemask_epi8(mask) as u32
}

/// Checks which of 16 chars are a given char, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn equals(chars: __m128i, c: u8) -> __m128i {
    _mm_cmpeq_epi8(chars, _mm_set1_epi8(c as i8))
}

/// Selects the bytes of `a` where the `mask` is set and the bytes of `b` elsewhere.
#[inline]
#[target_feature(enable = "ssse3")]
fn select(mask: __m128i, a: __m128i, b: __m128i) -> __m128i {
    _mm_or_si128(_mm_and_si128(mask, a), _mm_andnot_si128(mask, b))
}

/// Xors the lanes of 16 chars that are a given char.
#[inline]
#[target_feature(enable = "ssse3")]
fn replace(chars: __m128i, from: u8, xor: __m128i) -> __m128i {
    _mm_xor_si128(chars, _mm_and_si128(equals(chars, from), xor))
}

/// Checks which of 16 chars are not in a class, as `0xFF` lanes.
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

/// Gets how many bytes of the data it counted and how many of them are escaped.
#[inline]
pub(crate) fn count_blocks(percent: &Percent, data: &[u8]) -> (usize, usize) {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { count_blocks_ssse3(percent, data) }
    } else {
        (0, 0)
    }
}

/// The SSSE3 implementation of [count_blocks].
#[target_feature(enable = "ssse3")]
fn count_blocks_ssse3(percent: &Percent, data: &[u8]) -> (usize, usize) {
    let classes: Classes = Classes::new(percent.pass_bits());
    loops::count_needs(
        data,
        |block: &[u8; 64]| count_needs(classes, block),
        |chunk: &[u8]| lane_bits(needs(classes, load(chunk))),
    )
}

/// Counts the chars of a block that are escaped.
#[inline]
#[target_feature(enable = "ssse3")]
fn count_needs(classes: Classes, block: &[u8; 64]) -> usize {
    let bits: u64 = [0, 16, 32, 48].iter().fold(0, |bits: u64, i: &usize| {
        bits | ((lane_bits(needs(classes, load(&block[*i..]))) as u64) << i)
    });
    bits.count_ones() as usize
}

/// Encodes the start of the data and gets how many bytes it encoded and how many it wrote.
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

/// The SSSE3 implementation of [encode_blocks].
#[target_feature(enable = "ssse3")]
pub(super) fn encode_blocks_ssse3(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    // The encoding of a form config is its own code. So the other configs don't replace the spaces.
    if percent.is_form() {
        Encoding::<true>::new(percent).encode(data, target)
    } else {
        Encoding::<false>::new(percent).encode(data, target)
    }
}

impl<const FORM: bool> Encoding<FORM> {
    //! Encoding

    /// Encodes the start of the data and gets how many bytes it encoded and how many it wrote.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        loops::encode(
            data,
            target,
            |data: &[u8], target: &mut [MaybeUninit<u8>]| self.encode_block(load(data), target),
            |data: &[u8], target: &mut [MaybeUninit<u8>]| self.encode_plain(load(data), target),
        )
    }

    /// Encodes 16 bytes and gets the encoded length.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_block(&self, bytes: __m128i, target: &mut [MaybeUninit<u8>]) -> usize {
        let needs: __m128i = needs(self.classes, bytes);
        let bits: u32 = lane_bits(needs);
        if bits == 0 {
            store(target, self.plain_chars(bytes));
            return 16;
        }
        let halves: [Half; 2] = self.halves(needs, bytes);
        let len: usize = halves[0].encode(bits as u8, target);
        len + halves[1].encode((bits >> 8) as u8, &mut target[len..])
    }

    /// Encodes 16 bytes directly when none of them are escaped and gets whether it did.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_plain(&self, bytes: __m128i, target: &mut [MaybeUninit<u8>]) -> bool {
        if lane_bits(needs(self.classes, bytes)) != 0 {
            return false;
        }
        store(target, self.plain_chars(bytes));
        true
    }

    /// Gets the chars that 16 bytes are encoded as when they aren't escaped.
    ///
    /// # Note
    /// - They are the bytes themselves. A form config has a `+` for each space.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn plain_chars(&self, bytes: __m128i) -> __m128i {
        if FORM {
            replace(bytes, b' ', self.plus)
        } else {
            bytes
        }
    }

    /// Gets the chars of the 2 halves of 16 bytes.
    ///
    /// # Note
    /// - The `needs` mask has the escaped bytes. Their 1st char is a `%`.
    /// - The 1st char of any other byte is the byte itself. Or it's a `+` for a space with a form
    ///   config.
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
            Half::new(_mm_unpacklo_epi8(first, high), low),
            Half::new(_mm_unpackhi_epi8(first, high), _mm_srli_si128::<8>(low)),
        ]
    }
}

impl Half {
    //! Encoding

    /// Writes the encoded chars of the lanes and gets their length.
    ///
    /// # Note
    /// - The `mask` has the escaped lanes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn encode(&self, mask: u8, target: &mut [MaybeUninit<u8>]) -> usize {
        let shuffle: &[u8; 24] = &ENCODE_SHUFFLES[mask as usize];
        store(target, self.shuffle(load(shuffle)));
        // SAFETY: The tail of the shuffle is 8 bytes. The load is unaligned.
        let tail_shuffle: __m128i =
            unsafe { _mm_loadl_epi64(shuffle[16..].as_ptr().cast::<__m128i>()) };
        let tail: __m128i = self.shuffle(tail_shuffle);
        // SAFETY: The slice checks that there are 8 bytes. The store is unaligned.
        unsafe { _mm_storel_epi64(target[16..24].as_mut_ptr().cast::<__m128i>(), tail) };
        8 + 2 * mask.count_ones() as usize
    }

    /// Picks the chars of the indices.
    ///
    /// # Note
    /// - An index without the top bit picks from the `pairs`.
    /// - One with the top bit picks from the `low` chars.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn shuffle(&self, indices: __m128i) -> __m128i {
        let low_indices: __m128i = _mm_xor_si128(indices, _mm_set1_epi8(0x80u8 as i8));
        let low: __m128i = _mm_shuffle_epi8(self.low, low_indices);
        _mm_or_si128(_mm_shuffle_epi8(self.pairs, indices), low)
    }
}

/// Checks which of 16 values are at most a maximum, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn at_most(values: __m128i, max: u8) -> __m128i {
    _mm_cmpeq_epi8(_mm_min_epu8(values, _mm_set1_epi8(max as i8)), values)
}

/// Checks if each of 16 chars is a digit, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn is_digit(chars: __m128i) -> __m128i {
    at_most(_mm_sub_epi8(chars, _mm_set1_epi8(b'0' as i8)), 9)
}

/// Checks if each of 16 chars is a hex char in either case, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn is_hex(chars: __m128i) -> __m128i {
    let lower: __m128i = _mm_or_si128(chars, _mm_set1_epi8(0x20));
    let letter: __m128i = at_most(_mm_sub_epi8(lower, _mm_set1_epi8(b'a' as i8)), 5);
    _mm_or_si128(is_digit(chars), letter)
}

/// Checks if each of 16 chars is a hex char in the case of a config, as `0xFF` lanes.
///
/// # Note
/// - The `letter` is the hex letter A in that case, in every lane.
#[inline]
#[target_feature(enable = "ssse3")]
fn is_canonical_hex(chars: __m128i, letter: __m128i) -> __m128i {
    _mm_or_si128(is_digit(chars), at_most(_mm_sub_epi8(chars, letter), 5))
}

/// Gets the values of 16 hex chars.
///
/// # Note
/// - It gets them like [Hex::decode_byte](crate::hex::Hex::decode_byte).
/// - The value of a letter is its low nibble plus 9. A letter has the `0x40` bit.
#[inline]
#[target_feature(enable = "ssse3")]
fn hex_values(chars: __m128i) -> __m128i {
    let letter: __m128i = equals(_mm_and_si128(chars, _mm_set1_epi8(0x40)), 0x40);
    let nine: __m128i = _mm_and_si128(letter, _mm_set1_epi8(9));
    _mm_add_epi8(_mm_and_si128(chars, _mm_set1_epi8(0x0F)), nine)
}

/// Decodes the bytes of the escapes of a window.
#[inline]
#[target_feature(enable = "ssse3")]
fn escaped_bytes(window: Window) -> __m128i {
    // The shift is of 16-bit lanes. So the bits shifted into the next byte are cleared.
    let high: __m128i = _mm_slli_epi16::<4>(hex_values(window.next));
    let high: __m128i = _mm_and_si128(high, _mm_set1_epi8(0xF0u8 as i8));
    _mm_or_si128(
        high,
        _mm_and_si128(hex_values(window.after_next), _mm_set1_epi8(0x0F)),
    )
}

/// Checks which chars of a window start an escape, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn escapes(window: Window) -> __m128i {
    let hex: __m128i = _mm_and_si128(is_hex(window.next), is_hex(window.after_next));
    _mm_and_si128(equals(window.chars, b'%'), hex)
}

/// Gets how many bytes of the data it counted and how many escapes start in them.
#[inline]
pub(crate) fn count_escape_blocks(data: &[u8]) -> (usize, usize) {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { count_escape_blocks_ssse3(data) }
    } else {
        (0, 0)
    }
}

/// The SSSE3 implementation of [count_escape_blocks].
#[target_feature(enable = "ssse3")]
fn count_escape_blocks_ssse3(data: &[u8]) -> (usize, usize) {
    loops::count_escapes(data, |data: &[u8]| lane_bits(escapes(Window::new(data))))
}

/// Decodes the start of the data and gets how many chars it decoded and how many bytes it wrote.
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

/// The SSSE3 implementation of [decode_blocks].
#[target_feature(enable = "ssse3")]
pub(super) fn decode_blocks_ssse3(
    percent: &Percent,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    // The decoding of a form config is its own code.
    // So the other configs don't replace the `+` chars.
    if percent.is_form() {
        Decoding::<true>::new(percent).decode(data, target)
    } else {
        Decoding::<false>::new(percent).decode(data, target)
    }
}

impl<const FORM: bool> Decoding<FORM> {
    //! Decoding

    /// Decodes the start of the data and gets how many bytes it decoded and how many it wrote.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        loops::decode(
            data,
            target,
            |data: &[u8], carry: u32, target: &mut [MaybeUninit<u8>]| {
                self.decode_block(data, carry, target)
            },
        )
    }

    /// Decodes the first 16 chars of the data and gets the decoded length and the next carry.
    ///
    /// # Note
    /// - It skips the hex chars of the `carry` from the last block.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode_block(
        &self,
        data: &[u8],
        carry: u32,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let chars: __m128i = load(data);
        let percents: __m128i = equals(chars, b'%');
        let plain: __m128i = if FORM {
            replace(chars, b'+', self.plus)
        } else {
            chars
        };
        if carry == 0 && lane_bits(percents) == 0 {
            store(target, plain);
            return (16, 0);
        }
        let window: Window = Window {
            chars,
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        };
        let hex: __m128i = _mm_and_si128(is_hex(window.next), is_hex(window.after_next));
        let escapes: __m128i = _mm_and_si128(percents, hex);
        let values: __m128i = select(escapes, escaped_bytes(window), plain);
        let escape_bits: u32 = lane_bits(escapes);
        // The 2 hex chars of each escape are dropped. They can be in the next block.
        let drops: u32 = (escape_bits << 1) | (escape_bits << 2) | carry;
        let keep: u32 = !drops & 0xFFFF;
        let len: usize = decode_half(values, keep as u8, 0, target);
        let len: usize = len + decode_half(values, (keep >> 8) as u8, 8, &mut target[len..]);
        (len, drops >> 16)
    }
}

/// Writes the kept values of 8 lanes and gets how many it kept.
///
/// # Note
/// - The lanes start at the `offset`.
/// - The `mask` has the kept lanes.
#[inline]
#[target_feature(enable = "ssse3")]
pub(super) fn decode_half(
    values: __m128i,
    mask: u8,
    offset: u8,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: The shuffle is 8 bytes. The load is unaligned.
    let shuffle: __m128i =
        unsafe { _mm_loadl_epi64(DECODE_SHUFFLES[mask as usize].as_ptr().cast::<__m128i>()) };
    let bytes: __m128i =
        _mm_shuffle_epi8(values, _mm_add_epi8(shuffle, _mm_set1_epi8(offset as i8)));
    // SAFETY: The slice checks that there are 8 bytes. The store is unaligned.
    unsafe { _mm_storel_epi64(target[..8].as_mut_ptr().cast::<__m128i>(), bytes) };
    mask.count_ones() as usize
}

/// Checks if the start of the data is valid and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a char is invalid.
#[inline]
pub(crate) fn valid_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { check_blocks_ssse3(percent, data, false) }
    } else {
        Some(0)
    }
}

/// Checks if the start of the data is canonical and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a char is not canonical.
#[inline]
pub(crate) fn canonical_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    if has_ssse3() {
        // SAFETY: The CPU supports SSSE3.
        unsafe { check_blocks_ssse3(percent, data, true) }
    } else {
        Some(0)
    }
}

/// The SSSE3 implementation of [valid_blocks] and [canonical_blocks].
#[target_feature(enable = "ssse3")]
fn check_blocks_ssse3(percent: &Percent, data: &[u8], canonical: bool) -> Option<usize> {
    let checks: Checks = Checks::new(percent, canonical);
    loops::check(data, |data: &[u8]| checks.is_valid_block(data))
}

impl Checks {
    //! Checks

    /// Checks if every char in the first 16 bytes of the data is valid.
    ///
    /// # Note
    /// - Canonical checks also check if every char is canonical.
    /// - A char that is not valid as itself must be the `%` of an escape.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn is_valid_block(&self, data: &[u8]) -> bool {
        let chars: __m128i = load(data);
        let invalid: __m128i = needs(self.valid, chars);
        if lane_bits(invalid) == 0 {
            return true;
        }
        let window: Window = Window {
            chars,
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        };
        let escapes: __m128i = if self.canonical {
            self.canonical_escapes(window)
        } else {
            escapes(window)
        };
        lane_bits(_mm_andnot_si128(escapes, invalid)) == 0
    }

    /// Checks which chars of a window start a canonical escape, as `0xFF` lanes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn canonical_escapes(&self, window: Window) -> __m128i {
        let hex: __m128i = _mm_and_si128(
            is_canonical_hex(window.next, self.letter),
            is_canonical_hex(window.after_next, self.letter),
        );
        // A canonical escape is of a byte that the config escapes.
        let needs: __m128i = needs(self.pass, escaped_bytes(window));
        _mm_and_si128(_mm_and_si128(equals(window.chars, b'%'), hex), needs)
    }
}
