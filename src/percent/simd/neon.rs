use crate::percent::Percent;
use crate::percent::simd::loops;
use crate::percent::simd::tables::{DECODE_SHUFFLES, ENCODE_SHUFFLES, LANE_BITS};
use crate::util::HIGH_NIBBLE_BITS;
use core::arch::aarch64::{
    uint8x8_t, uint8x16_t, uint8x16x3_t, vadd_u8, vaddq_u8, vaddv_u8, vaddvq_u8, vandq_u8,
    vbslq_u8, vceqq_u8, vcltq_u8, vdup_n_u8, vdupq_n_u8, veorq_u8, vget_high_u8, vget_low_u8,
    vld1_u8, vld1q_u8, vmaxvq_u8, vminvq_u8, vmlaq_u8, vmvnq_u8, vorrq_u8, vqtbl1_u8, vqtbl1q_u8,
    vqtbl3_u8, vqtbl3q_u8, vshlq_n_u8, vshrq_n_u8, vst1_u8, vst1q_u8, vst3q_u8, vsubq_u8, vtstq_u8,
};
use core::mem::MaybeUninit;

/// The data length from which [count_blocks] and [encode_blocks] beat the scalar code.
pub(crate) const MIN_ENCODE_LEN: usize = 16;

/// The data length from which [count_escape_blocks] and [decode_blocks] beat the scalar code.
pub(crate) const MIN_DECODE_LEN: usize = 18;

/// The bits to check if chars are in a class. (ex: the chars that a config doesn't escape)
#[must_use]
#[derive(Copy, Clone)]
struct Classes {
    pass_bits: uint8x16_t,
    high_bits: uint8x16_t,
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
    chars: uint8x16_t,

    /// The [Percent::plus_xor] in every lane.
    plus: uint8x16_t,
}

/// The 16 chars of a block, the 16 chars after each of them and the 16 chars after those.
#[must_use]
#[derive(Copy, Clone)]
struct Window {
    chars: uint8x16_t,
    next: uint8x16_t,
    after_next: uint8x16_t,
}

/// The vectors to decode blocks with a config.
///
/// # Note
/// - The `FORM` is `true` for a form config.
#[must_use]
#[derive(Copy, Clone)]
struct Decoding<const FORM: bool> {
    /// The [Percent::plus_xor] in every lane.
    plus: uint8x16_t,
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
    letter: uint8x16_t,

    canonical: bool,
}

impl Classes {
    //! Construction

    /// Creates the [Classes].
    ///
    /// # Note
    /// - The `pass_bits` have the bit of the high nibble of each char in the class, by low nibble.
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(pass_bits: &[u8; 16]) -> Self {
        // SAFETY: Both tables are 16 bytes.
        unsafe {
            Self {
                pass_bits: vld1q_u8(pass_bits.as_ptr()),
                high_bits: vld1q_u8(HIGH_NIBBLE_BITS.as_ptr()),
            }
        }
    }
}

impl<const FORM: bool> Encoding<FORM> {
    //! Construction

    /// Creates the [Encoding].
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(percent: &Percent) -> Self {
        Self {
            classes: Classes::new(percent.pass_bits()),
            // SAFETY: The hex chars are 16 bytes.
            chars: unsafe { vld1q_u8(percent.hex().chars().as_ptr()) },
            plus: vdupq_n_u8(percent.plus_xor()),
        }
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
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
    fn new(percent: &Percent) -> Self {
        Self {
            plus: vdupq_n_u8(percent.plus_xor()),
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
    #[target_feature(enable = "neon")]
    fn new(percent: &Percent, canonical: bool) -> Self {
        Self {
            valid: Classes::new(percent.valid_bits()),
            pass: Classes::new(percent.pass_bits()),
            letter: vdupq_n_u8(percent.hex().chars()[10]),
            canonical,
        }
    }
}

/// Loads 16 bytes from the start of the data.
#[inline]
#[target_feature(enable = "neon")]
fn load(data: &[u8]) -> uint8x16_t {
    // SAFETY: The slice checks that there are 16 bytes.
    unsafe { vld1q_u8(data[..16].as_ptr()) }
}

/// Stores 16 bytes at the start of the target.
#[inline]
#[target_feature(enable = "neon")]
fn store(target: &mut [MaybeUninit<u8>], bytes: uint8x16_t) {
    // SAFETY: The slice checks that there are 16 bytes.
    unsafe { vst1q_u8(target[..16].as_mut_ptr().cast::<u8>(), bytes) };
}

/// Gathers the `0xFF` lanes of a mask into the bits of 2 bytes, for the first and last 8 lanes.
#[inline]
#[target_feature(enable = "neon")]
fn lane_bits(mask: uint8x16_t) -> (u8, u8) {
    // SAFETY: The `LANE_BITS` are 16 bytes.
    let bits: uint8x16_t = vandq_u8(mask, unsafe { vld1q_u8(LANE_BITS.as_ptr()) });
    (vaddv_u8(vget_low_u8(bits)), vaddv_u8(vget_high_u8(bits)))
}

/// Gathers the `0xFF` lanes of a mask into the low 16 bits.
#[inline]
#[target_feature(enable = "neon")]
fn lane_mask(mask: uint8x16_t) -> u32 {
    let (low, high): (u8, u8) = lane_bits(mask);
    (low as u32) | ((high as u32) << 8)
}

/// Xors the lanes of 16 chars that are a given char.
#[inline]
#[target_feature(enable = "neon")]
fn replace(chars: uint8x16_t, from: u8, xor: uint8x16_t) -> uint8x16_t {
    veorq_u8(chars, vandq_u8(vceqq_u8(chars, vdupq_n_u8(from)), xor))
}

/// Checks which of 16 chars are in a class, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn pass(classes: Classes, chars: uint8x16_t) -> uint8x16_t {
    let low: uint8x16_t = vqtbl1q_u8(classes.pass_bits, vandq_u8(chars, vdupq_n_u8(0x0F)));
    vtstq_u8(low, vqtbl1q_u8(classes.high_bits, vshrq_n_u8::<4>(chars)))
}

/// Gets how many bytes of the data it counted and how many of them are escaped.
#[inline]
pub(crate) fn count_blocks(percent: &Percent, data: &[u8]) -> (usize, usize) {
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { count_blocks_neon(percent, data) }
}

/// The NEON implementation of [count_blocks].
#[inline]
#[target_feature(enable = "neon")]
fn count_blocks_neon(percent: &Percent, data: &[u8]) -> (usize, usize) {
    let classes: Classes = Classes::new(percent.pass_bits());
    loops::count_needs(
        data,
        |block: &[u8; 64]| 64 - count_passes(classes, block),
        |chunk: &[u8]| lane_mask(vmvnq_u8(pass(classes, load(chunk)))),
    )
}

/// Counts the chars of a block that are not escaped.
#[inline]
#[target_feature(enable = "neon")]
fn count_passes(classes: Classes, block: &[u8; 64]) -> usize {
    // Each lane counts the chars of the 4 vectors that are not escaped.
    // The counts come from the top bits of their masks.
    let counts: uint8x16_t =
        [0, 16, 32, 48]
            .iter()
            .fold(vdupq_n_u8(0), |counts: uint8x16_t, i: &usize| {
                vaddq_u8(counts, vshrq_n_u8::<7>(pass(classes, load(&block[*i..]))))
            });
    vaddvq_u8(counts) as usize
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
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { encode_blocks_neon(percent, data, target) }
}

/// The NEON implementation of [encode_blocks].
#[inline]
#[target_feature(enable = "neon")]
fn encode_blocks_neon(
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
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
    fn encode_block(&self, bytes: uint8x16_t, target: &mut [MaybeUninit<u8>]) -> usize {
        let needs: uint8x16_t = vmvnq_u8(pass(self.classes, bytes));
        if vmaxvq_u8(needs) == 0 {
            store(target, self.plain_chars(bytes));
            return 16;
        }
        let encoded: uint8x16x3_t = self.encoded_chars(needs, bytes);
        if vminvq_u8(needs) != 0 {
            // SAFETY: The slice checks that there are 48 bytes.
            // The store interleaves the 3 chars of each byte.
            unsafe { vst3q_u8(target[..48].as_mut_ptr().cast::<u8>(), encoded) };
            return 48;
        }

        let (low, high): (u8, u8) = lane_bits(needs);
        let len: usize = encode_half(encoded, low, 0, target);
        len + encode_half(encoded, high, 8, &mut target[len..])
    }

    /// Encodes 16 bytes directly when none of them are escaped and gets whether it did.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_plain(&self, bytes: uint8x16_t, target: &mut [MaybeUninit<u8>]) -> bool {
        let needs: uint8x16_t = vmvnq_u8(pass(self.classes, bytes));
        if vmaxvq_u8(needs) != 0 {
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
    #[target_feature(enable = "neon")]
    fn plain_chars(&self, bytes: uint8x16_t) -> uint8x16_t {
        if FORM {
            replace(bytes, b' ', self.plus)
        } else {
            bytes
        }
    }

    /// Gets the 1st, high hex and low hex chars of 16 bytes.
    ///
    /// # Note
    /// - The `needs` mask has the escaped bytes. Their 1st char is a `%`.
    /// - The 1st char of any other byte is the byte itself. Or it's a `+` for a space with a form
    ///   config.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encoded_chars(&self, needs: uint8x16_t, bytes: uint8x16_t) -> uint8x16x3_t {
        uint8x16x3_t(
            vbslq_u8(needs, vdupq_n_u8(b'%'), self.plain_chars(bytes)),
            vqtbl1q_u8(self.chars, vshrq_n_u8::<4>(bytes)),
            vqtbl1q_u8(self.chars, vandq_u8(bytes, vdupq_n_u8(0x0F))),
        )
    }
}

/// Writes the encoded chars of 8 lanes and gets their length.
///
/// # Note
/// - The lanes start at the `offset`.
/// - The `mask` has the escaped lanes.
#[inline]
#[target_feature(enable = "neon")]
fn encode_half(
    encoded: uint8x16x3_t,
    mask: u8,
    offset: u8,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let shuffle: &[u8; 24] = &ENCODE_SHUFFLES[mask as usize];
    store(
        target,
        vqtbl3q_u8(encoded, vaddq_u8(load(shuffle), vdupq_n_u8(offset))),
    );
    // SAFETY: The tail of the shuffle is 8 bytes.
    let second_shuffle: uint8x8_t = vadd_u8(
        unsafe { vld1_u8(shuffle[16..].as_ptr()) },
        vdup_n_u8(offset),
    );
    let second: uint8x8_t = vqtbl3_u8(encoded, second_shuffle);
    // SAFETY: The slice checks that there are 8 bytes.
    unsafe { vst1_u8(target[16..24].as_mut_ptr().cast::<u8>(), second) };
    8 + 2 * mask.count_ones() as usize
}

/// Checks if each of 16 chars is a hex char in either case, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn is_hex(chars: uint8x16_t) -> uint8x16_t {
    let digit: uint8x16_t = vcltq_u8(vsubq_u8(chars, vdupq_n_u8(b'0')), vdupq_n_u8(10));
    let lower: uint8x16_t = vorrq_u8(chars, vdupq_n_u8(0x20));
    let letter: uint8x16_t = vcltq_u8(vsubq_u8(lower, vdupq_n_u8(b'a')), vdupq_n_u8(6));
    vorrq_u8(digit, letter)
}

/// Checks if each of 16 chars is a hex char in the case of a config, as `0xFF` lanes.
///
/// # Note
/// - The `letter` is the hex letter A in that case, in every lane.
#[inline]
#[target_feature(enable = "neon")]
fn is_canonical_hex(chars: uint8x16_t, letter: uint8x16_t) -> uint8x16_t {
    let digit: uint8x16_t = vcltq_u8(vsubq_u8(chars, vdupq_n_u8(b'0')), vdupq_n_u8(10));
    vorrq_u8(digit, vcltq_u8(vsubq_u8(chars, letter), vdupq_n_u8(6)))
}

/// Decodes the bytes of the escapes of a window.
///
/// # Note
/// - It decodes them like [Hex::decode_byte](crate::hex::Hex::decode_byte).
#[inline]
#[target_feature(enable = "neon")]
fn escaped_bytes(window: Window) -> uint8x16_t {
    let high: uint8x16_t = vandq_u8(window.next, vdupq_n_u8(0x0F));
    let high: uint8x16_t = vmlaq_u8(high, vshrq_n_u8::<6>(window.next), vdupq_n_u8(9));
    let low: uint8x16_t = vandq_u8(window.after_next, vdupq_n_u8(0x0F));
    let low: uint8x16_t = vmlaq_u8(low, vshrq_n_u8::<6>(window.after_next), vdupq_n_u8(9));
    vorrq_u8(vshlq_n_u8::<4>(high), low)
}

/// Checks which chars of a window start an escape, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn escapes(window: Window) -> uint8x16_t {
    let percents: uint8x16_t = vceqq_u8(window.chars, vdupq_n_u8(b'%'));
    let hex: uint8x16_t = vandq_u8(is_hex(window.next), is_hex(window.after_next));
    vandq_u8(percents, hex)
}

/// Gets how many bytes of the data it counted and how many escapes start in them.
#[inline]
pub(crate) fn count_escape_blocks(data: &[u8]) -> (usize, usize) {
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { count_escape_blocks_neon(data) }
}

/// The NEON implementation of [count_escape_blocks].
#[inline]
#[target_feature(enable = "neon")]
fn count_escape_blocks_neon(data: &[u8]) -> (usize, usize) {
    loops::count_escapes(data, |data: &[u8]| lane_mask(escapes(Window::new(data))))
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
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { decode_blocks_neon(percent, data, target) }
}

/// The NEON implementation of [decode_blocks].
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon(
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
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
    fn decode_block(
        &self,
        data: &[u8],
        carry: u32,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let chars: uint8x16_t = load(data);
        let percents: uint8x16_t = vceqq_u8(chars, vdupq_n_u8(b'%'));
        let plain: uint8x16_t = if FORM {
            replace(chars, b'+', self.plus)
        } else {
            chars
        };
        if carry == 0 && vmaxvq_u8(percents) == 0 {
            store(target, plain);
            return (16, 0);
        }
        let window: Window = Window {
            chars,
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        };
        let hex: uint8x16_t = vandq_u8(is_hex(window.next), is_hex(window.after_next));
        let escapes: uint8x16_t = vandq_u8(percents, hex);
        let values: uint8x16_t = vbslq_u8(escapes, escaped_bytes(window), plain);
        let escape_bits: u32 = lane_mask(escapes);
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
#[target_feature(enable = "neon")]
fn decode_half(values: uint8x16_t, mask: u8, offset: u8, target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: The shuffle is 8 bytes.
    let shuffle: uint8x8_t = unsafe { vld1_u8(DECODE_SHUFFLES[mask as usize].as_ptr()) };
    let bytes: uint8x8_t = vqtbl1_u8(values, vadd_u8(shuffle, vdup_n_u8(offset)));
    // SAFETY: The slice checks that there are 8 bytes.
    unsafe { vst1_u8(target[..8].as_mut_ptr().cast::<u8>(), bytes) };
    mask.count_ones() as usize
}

/// Checks if the start of the data is valid and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a char is invalid.
#[inline]
pub(crate) fn valid_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { check_blocks_neon(percent, data, false) }
}

/// Checks if the start of the data is canonical and gets how many bytes it checked.
///
/// # Note
/// - It's `None` if a char is not canonical.
#[inline]
pub(crate) fn canonical_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { check_blocks_neon(percent, data, true) }
}

/// The NEON implementation of [valid_blocks] and [canonical_blocks].
#[inline]
#[target_feature(enable = "neon")]
fn check_blocks_neon(percent: &Percent, data: &[u8], canonical: bool) -> Option<usize> {
    let checks: Checks = Checks::new(percent, canonical);
    loops::check(data, |data: &[u8]| checks.is_valid_block(data))
}

impl Checks {
    //! Checks

    /// Checks if every char in the first 16 bytes of the data is valid.
    ///
    /// # Note
    /// - Canonical checks also check if every char is canonical.
    #[inline]
    #[target_feature(enable = "neon")]
    fn is_valid_block(&self, data: &[u8]) -> bool {
        let chars: uint8x16_t = load(data);
        let valid: uint8x16_t = pass(self.valid, chars);
        if vminvq_u8(valid) != 0 {
            return true;
        }
        let window: Window = Window {
            chars,
            next: load(&data[1..]),
            after_next: load(&data[2..]),
        };
        let escapes: uint8x16_t = if self.canonical {
            self.canonical_escapes(window)
        } else {
            escapes(window)
        };
        vminvq_u8(vorrq_u8(valid, escapes)) != 0
    }

    /// Checks which chars of a window start a canonical escape, as `0xFF` lanes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn canonical_escapes(&self, window: Window) -> uint8x16_t {
        let percents: uint8x16_t = vceqq_u8(window.chars, vdupq_n_u8(b'%'));
        let hex: uint8x16_t = vandq_u8(
            is_canonical_hex(window.next, self.letter),
            is_canonical_hex(window.after_next, self.letter),
        );
        // A canonical escape is of a byte that the config escapes.
        let needs: uint8x16_t = vmvnq_u8(pass(self.pass, escaped_bytes(window)));
        vandq_u8(vandq_u8(percents, hex), needs)
    }
}
