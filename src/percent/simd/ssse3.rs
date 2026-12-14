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

/// Loads 16 bytes from the start of the `data`.
#[inline]
#[target_feature(enable = "ssse3")]
fn load(data: &[u8]) -> __m128i {
    // SAFETY: The slice is 16 bytes, which the index checks, and the load is unaligned.
    unsafe { _mm_loadu_si128(data[..16].as_ptr().cast::<__m128i>()) }
}

/// Stores the 16 `bytes` at the start of the `target`.
#[inline]
#[target_feature(enable = "ssse3")]
fn store(target: &mut [MaybeUninit<u8>], bytes: __m128i) {
    // SAFETY: The slice is 16 bytes, which the index checks, and the store is unaligned.
    unsafe { _mm_storeu_si128(target[..16].as_mut_ptr().cast::<__m128i>(), bytes) };
}

/// Gathers the top bits of the 16 lanes of the `mask` into the low 16 bits.
#[inline]
#[target_feature(enable = "ssse3")]
fn lane_bits(mask: __m128i) -> u32 {
    _mm_movemask_epi8(mask) as u32
}

/// Checks which of the 16 `chars` are the `c` char, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "ssse3")]
fn equals(chars: __m128i, c: u8) -> __m128i {
    _mm_cmpeq_epi8(chars, _mm_set1_epi8(c as i8))
}

/// Selects the lanes of `a` where the `mask` is `0xFF`, and the lanes of `b` elsewhere.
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

impl Classes {
    //! Construction

    /// Loads the classes of the `pass_bits`.
    ///
    /// The `pass_bits` have the bit of the high nibble of each char in the class, by low nibble.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn new(pass_bits: &[u8; 16]) -> Self {
        Self {
            pass_bits: load(pass_bits),
            high_bits: load(&HIGH_NIBBLE_BITS),
        }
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
/// Returns the number of `data` bytes counted and the number of them that need encoding.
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
    let classes: Classes = Classes::new(percent.pass_bits());
    loops::count_needs(
        data,
        |block| count_needs(classes, block),
        |chunk| lane_bits(needs(classes, load(chunk))),
    )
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
/// Returns the number of `data` bytes encoded and the number of `target` bytes written.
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
pub(super) fn encode_blocks_ssse3(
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
    chars: __m128i,
    plus: __m128i,
}

impl<const FORM: bool> Encoding<FORM> {
    //! Construction

    /// Creates the encoding of the `percent` config.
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

impl<const FORM: bool> Encoding<FORM> {
    //! Encoding

    /// Encodes the `data` into the `target`.
    ///
    /// Returns the number of `data` bytes encoded and the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        loops::encode(
            data,
            target,
            |data, target| self.encode_block(load(data), target),
            |data, target| self.encode_plain(load(data), target),
        )
    }

    /// Encodes the 16 `bytes` into the `target`.
    ///
    /// Returns the length of the encoded bytes.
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

    /// Encodes the 16 `bytes` directly into the `target` when none of them need `%XX` encoding.
    ///
    /// Returns `false` if any byte needs `%XX` encoding.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn encode_plain(&self, bytes: __m128i, target: &mut [MaybeUninit<u8>]) -> bool {
        if lane_bits(needs(self.classes, bytes)) != 0 {
            return false;
        }
        store(target, self.plain_chars(bytes));
        true
    }

    /// Gets the chars of the 16 `bytes` that don't need encoding as `%XX`.
    ///
    /// They are the bytes, or a `+` for a space in form.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn plain_chars(&self, bytes: __m128i) -> __m128i {
        if FORM {
            replace(bytes, b' ', self.plus)
        } else {
            bytes
        }
    }

    /// Gets the chars of the 2 halves of the 16 `bytes`.
    ///
    /// # Note
    /// - The 1st char of the bytes that `needs` encoding is a `%`.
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
            Half::new(_mm_unpacklo_epi8(first, high), low),
            Half::new(_mm_unpackhi_epi8(first, high), _mm_srli_si128::<8>(low)),
        ]
    }
}

/// The chars of 8 lanes for encoding.
#[derive(Copy, Clone)]
pub(super) struct Half {
    pairs: __m128i,
    low: __m128i,
}

impl Half {
    //! Construction

    /// Creates the chars of 8 lanes.
    ///
    /// The `pairs` are the 1st and high hex chars of the lanes.
    /// The `low` hex chars of the lanes are in its first 8 bytes.
    #[inline(always)]
    pub(super) fn new(pairs: __m128i, low: __m128i) -> Self {
        Self { pairs, low }
    }
}

impl Half {
    //! Encoding

    /// Writes the chars into the `target`, by the `mask` of the lanes that need encoding.
    ///
    /// Returns the length of the encoded lanes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub(super) fn encode(&self, mask: u8, target: &mut [MaybeUninit<u8>]) -> usize {
        let shuffle: &[u8; 24] = &ENCODE_SHUFFLES[mask as usize];
        store(target, self.shuffle(load(shuffle)));
        // SAFETY: The tail of the shuffle is 8 bytes, and the load is unaligned.
        let tail_shuffle: __m128i =
            unsafe { _mm_loadl_epi64(shuffle[16..].as_ptr().cast::<__m128i>()) };
        let tail: __m128i = self.shuffle(tail_shuffle);
        // SAFETY: The slice is 8 bytes, which the index checks, and the store is unaligned.
        unsafe { _mm_storel_epi64(target[16..24].as_mut_ptr().cast::<__m128i>(), tail) };
        8 + 2 * mask.count_ones() as usize
    }

    /// Picks the chars of the `indices`.
    ///
    /// An index without the top bit picks from the `pairs`.
    /// One with the top bit picks from the `low` chars.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn shuffle(&self, indices: __m128i) -> __m128i {
        let low_indices: __m128i = _mm_xor_si128(indices, _mm_set1_epi8(0x80u8 as i8));
        let low: __m128i = _mm_shuffle_epi8(self.low, low_indices);
        _mm_or_si128(_mm_shuffle_epi8(self.pairs, indices), low)
    }
}

/// The 16 chars of a block, the 16 chars after each of them and the 16 chars after those.
#[derive(Copy, Clone)]
struct Window {
    chars: __m128i,
    next: __m128i,
    after_next: __m128i,
}

impl Window {
    //! Construction

    /// Loads the window at the start of the `data`.
    ///
    /// # Note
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
/// - The value of a letter is its low nibble plus 9, and a letter has the `0x40` bit.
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
/// Returns the number of `data` bytes counted and the number of escapes in them.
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
    loops::count_escapes(data, |data| lane_bits(escapes(Window::new(data))))
}

/// Decodes the `data` into the `target` with the `percent` config.
///
/// Returns the number of `data` bytes decoded and the number of `target` bytes written.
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
    /// Returns the number of `data` bytes decoded and the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn decode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        loops::decode(data, target, |data, carry, target| {
            self.decode_block(data, carry, target)
        })
    }

    /// Decodes the 16 chars at the start of `data` into the `target`.
    ///
    /// It skips the hex chars of the `carry` from the last block.
    ///
    /// Returns the length of the decoded chars and the carry for the next block.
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
        // The 2 hex chars after each escape are dropped, and they can be in the next block.
        let drops: u32 = (escape_bits << 1) | (escape_bits << 2) | carry;
        let keep: u32 = !drops & 0xFFFF;
        let len: usize = decode_half(values, keep as u8, 0, target);
        let len: usize = len + decode_half(values, (keep >> 8) as u8, 8, &mut target[len..]);
        (len, drops >> 16)
    }
}

/// Writes the `values` of the 8 lanes from the `offset` into the `target`.
///
/// The `mask` has the kept lanes.
///
/// Returns the number of kept lanes.
#[inline]
#[target_feature(enable = "ssse3")]
pub(super) fn decode_half(
    values: __m128i,
    mask: u8,
    offset: u8,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: The shuffle is 8 bytes, and the load is unaligned.
    let shuffle: __m128i =
        unsafe { _mm_loadl_epi64(DECODE_SHUFFLES[mask as usize].as_ptr().cast::<__m128i>()) };
    let bytes: __m128i =
        _mm_shuffle_epi8(values, _mm_add_epi8(shuffle, _mm_set1_epi8(offset as i8)));
    // SAFETY: The slice is 8 bytes, which the index checks, and the store is unaligned.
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

/// The `valid_blocks` and `canonical_blocks` implementation.
///
/// It needs SSSE3 to call the intrinsics.
#[target_feature(enable = "ssse3")]
fn check_blocks_ssse3(percent: &Percent, data: &[u8], canonical: bool) -> Option<usize> {
    let checks: Checks = Checks::new(percent, canonical);
    loops::check(data, |data| checks.is_valid_block(data))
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

    /// Creates the checks of the `percent` config.
    ///
    /// They check if the chars are `canonical` or only valid.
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

impl Checks {
    //! Checks

    /// Checks if every char in the first 16 bytes of `data` is valid.
    ///
    /// Canonical checks also check if every char is canonical.
    ///
    /// # Note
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
