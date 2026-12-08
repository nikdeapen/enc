use crate::data::percent::simd::padding::{copy_data, padded, tail_len};
use crate::data::percent::simd::tables::{
    DECODE_SHUFFLES, ENCODE_SHUFFLES, HIGH_NIBBLE_BITS, LANE_BITS,
};
use crate::data::util::copy_short;
use crate::percent::Percent;
use core::arch::aarch64::{
    uint8x8_t, uint8x16_t, uint8x16x3_t, vadd_u8, vaddq_u8, vaddv_u8, vaddvq_u8, vandq_u8,
    vbslq_u8, vceqq_u8, vcltq_u8, vdup_n_u8, vdupq_n_u8, veorq_u8, vget_high_u8, vget_low_u8,
    vld1_u8, vld1q_u8, vmaxvq_u8, vminvq_u8, vmlaq_u8, vmvnq_u8, vorrq_u8, vqtbl1_u8, vqtbl1q_u8,
    vqtbl3q_u8, vshlq_n_u8, vshrq_n_u8, vst1_u8, vst1q_u8, vst3q_u8, vsubq_u8, vtstq_u8,
};
use core::mem::MaybeUninit;

/// An upper bound of the `target` bytes the encoding of a block writes, with the extra bytes of its shuffles.
const ENCODE_BLOCK_WRITE: usize = 64;

/// The most `target` bytes the decoding of a block writes, with the extra bytes of its shuffles.
const DECODE_BLOCK_WRITE: usize = 16;

/// Loads 16 bytes from the start of the `data`.
#[inline]
#[target_feature(enable = "neon")]
fn load(data: &[u8]) -> uint8x16_t {
    // SAFETY: The slice is 16 bytes, which the index checks.
    unsafe { vld1q_u8(data[..16].as_ptr()) }
}

/// Stores the 16 `bytes` at the start of the `target`.
#[inline]
#[target_feature(enable = "neon")]
fn store(target: &mut [MaybeUninit<u8>], bytes: uint8x16_t) {
    // SAFETY: The slice is 16 bytes, which the index checks.
    unsafe { vst1q_u8(target[..16].as_mut_ptr().cast::<u8>(), bytes) };
}

/// Gathers the `0xFF` lanes of the `mask` into the bits of 2 bytes, for the first & last 8 lanes.
#[inline]
#[target_feature(enable = "neon")]
fn lane_bits(mask: uint8x16_t) -> (u8, u8) {
    // SAFETY: The `LANE_BITS` are 16 bytes.
    let bits: uint8x16_t = vandq_u8(mask, unsafe { vld1q_u8(LANE_BITS.as_ptr()) });
    (vaddv_u8(vget_low_u8(bits)), vaddv_u8(vget_high_u8(bits)))
}

/// Counts the `0xFF` lanes of the `mask`.
#[inline]
#[target_feature(enable = "neon")]
fn lane_count(mask: uint8x16_t) -> usize {
    vaddvq_u8(vshrq_n_u8::<7>(mask)) as usize
}

/// The bits to check if chars are in a class, like the chars that are not encoded with a config.
#[derive(Copy, Clone)]
struct Classes {
    pass_bits: uint8x16_t,
    high_bits: uint8x16_t,
}

/// Loads the `Classes` of the `pass_bits`, which have the bit of the high nibble of each char in the class, by low nibble.
#[inline]
#[target_feature(enable = "neon")]
fn classes(pass_bits: &[u8; 16]) -> Classes {
    // SAFETY: Both tables are 16 bytes.
    unsafe {
        Classes {
            pass_bits: vld1q_u8(pass_bits.as_ptr()),
            high_bits: vld1q_u8(HIGH_NIBBLE_BITS.as_ptr()),
        }
    }
}

/// Xors the lanes of the 16 `chars` that are the `from` char with the `xor` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn replace(chars: uint8x16_t, from: u8, xor: uint8x16_t) -> uint8x16_t {
    veorq_u8(chars, vandq_u8(vceqq_u8(chars, vdupq_n_u8(from)), xor))
}

/// Checks which of the 16 `chars` are in the class, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn pass(classes: Classes, chars: uint8x16_t) -> uint8x16_t {
    let low: uint8x16_t = vqtbl1q_u8(classes.pass_bits, vandq_u8(chars, vdupq_n_u8(0x0F)));
    vtstq_u8(low, vqtbl1q_u8(classes.high_bits, vshrq_n_u8::<4>(chars)))
}

/// Counts the bytes of the `data` that need encoding with the `percent` config.
///
/// Returns the number of `data` bytes counted & the number of them that need encoding.
#[inline]
pub(crate) fn count_blocks(percent: &Percent, data: &[u8]) -> (usize, usize) {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { count_blocks_neon(percent, data) }
}

/// The `count_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn count_blocks_neon(percent: &Percent, data: &[u8]) -> (usize, usize) {
    let classes: Classes = classes(percent.pass_bits());
    let (blocks, tail): (&[[u8; 64]], &[u8]) = data.as_chunks::<64>();
    let tail: [u8; 64] = padded(tail);
    let passes: usize = blocks
        .iter()
        .chain([&tail])
        .map(|block| count_passes(classes, block))
        .sum();
    // The pad bytes are never encoded, so they're counted with the passes.
    (data.len(), (blocks.len() + 1) * 64 - passes)
}

/// Counts the chars of the `block` that are not encoded.
#[inline]
#[target_feature(enable = "neon")]
fn count_passes(classes: Classes, block: &[u8; 64]) -> usize {
    // Each lane counts the chars of the 4 vectors that are not encoded, from the top bits of their masks.
    let counts: uint8x16_t = [0, 16, 32, 48].iter().fold(vdupq_n_u8(0), |counts, i| {
        vaddq_u8(counts, vshrq_n_u8::<7>(pass(classes, load(&block[*i..]))))
    });
    vaddvq_u8(counts) as usize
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
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { encode_blocks_neon(percent, data, target) }
}

/// The `encode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn encode_blocks_neon(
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
    chars: uint8x16_t,
    plus: uint8x16_t,
}

impl<const FORM: bool> Encoding<FORM> {
    //! Construction

    /// Creates the encoding of the `percent` config.
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(percent: &Percent) -> Self {
        let pass: Classes = classes(percent.pass_bits());
        let valid: Classes = classes(percent.valid_bits());
        Self {
            classes: pass,
            // The chars encoded as themselves don't need encoding & are valid, which leaves out the space & the `+` in form.
            copies: Classes {
                pass_bits: vandq_u8(pass.pass_bits, valid.pass_bits),
                ..pass
            },
            // SAFETY: The hex chars are 16 bytes.
            chars: unsafe { vld1q_u8(percent.hex().chars().as_ptr()) },
            plus: vdupq_n_u8(percent.plus_xor()),
        }
    }
}

impl<const FORM: bool> Encoding<FORM> {
    //! Encoding

    /// Encodes the `data` into the `target`.
    ///
    /// Returns the number of `data` bytes encoded & the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> (usize, usize) {
        let (encoded, written): (usize, usize) = self.encode_full_blocks(data, target);
        let tail: usize = self.encode_tail(&data[encoded..], &mut target[written..]);
        (data.len(), written + tail)
    }

    /// Encodes the full 16-byte blocks of the `data` into the `target`, while it has room for the extra bytes of the shuffles.
    ///
    /// Returns the number of `data` bytes encoded & the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
    fn encode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
        let blocks: [u8; 64] = padded(tail);
        // A tail encoded as itself is copied, which is faster for short data.
        if count_passes(self.copies, &blocks) == 64 {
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
    #[target_feature(enable = "neon")]
    fn encode_block(&self, bytes: uint8x16_t, target: &mut [MaybeUninit<u8>]) -> usize {
        let needs: uint8x16_t = vmvnq_u8(pass(self.classes, bytes));
        let encoded: uint8x16x3_t = self.encoded_chars(needs, bytes);
        if vminvq_u8(needs) != 0 {
            // SAFETY: The slice is 48 bytes, which the index checks, & the store interleaves the 3 chars of each byte.
            unsafe { vst3q_u8(target[..48].as_mut_ptr().cast::<u8>(), encoded) };
            return 48;
        }

        let (low, high): (u8, u8) = lane_bits(needs);
        let len: usize = encode_half(encoded, low, 0, target);
        len + encode_half(encoded, high, 8, &mut target[len..])
    }

    /// Encodes the first `lanes` of the 16 `bytes` into the `target`, through a buffer with room for the extra bytes of the shuffles.
    ///
    /// Returns the length of the encoded lanes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_partial_block(
        &self,
        bytes: uint8x16_t,
        lanes: usize,
        target: &mut [MaybeUninit<u8>],
    ) -> usize {
        let needs: uint8x16_t = vmvnq_u8(pass(self.classes, bytes));
        let encoded: uint8x16x3_t = self.encoded_chars(needs, bytes);
        let (low, high): (u8, u8) = lane_bits(needs);
        // The halves are written at fixed offsets, so they're read back without waiting for their lengths.
        let mut buffer: [MaybeUninit<u8>; 64] = [MaybeUninit::uninit(); 64];
        let first: usize = encode_half(encoded, low, 0, &mut buffer);
        let second: usize = encode_half(encoded, high, 8, &mut buffer[32..]);
        // Each pad lane is encoded as one char at the end of its half.
        let first: usize = first - (8 - lanes.min(8));
        let second: usize = second - (16 - lanes.max(8));
        copy_short(&buffer[..first], &mut target[..first]);
        copy_short(&buffer[32..32 + second], &mut target[first..first + second]);
        first + second
    }

    /// Gets the chars of the 16 `bytes` that don't need encoding as `%XX`: the bytes, or a `+` for a space in form.
    #[inline]
    #[target_feature(enable = "neon")]
    fn plain_chars(&self, bytes: uint8x16_t) -> uint8x16_t {
        if FORM {
            replace(bytes, b' ', self.plus)
        } else {
            bytes
        }
    }

    /// Gets the 1st, high hex & low hex chars of the 16 `bytes`, where the 1st char of the bytes that `needs` encoding is a `%`.
    ///
    /// # Note
    /// - The 1st char of the other bytes is the byte, or a `+` for a space in form.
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

/// Writes the `encoded` chars of the 8 lanes from the `offset` into the `target`, by the `mask` of the lanes that need encoding.
///
/// Returns the length of the encoded lanes.
#[inline]
#[target_feature(enable = "neon")]
fn encode_half(
    encoded: uint8x16x3_t,
    mask: u8,
    offset: u8,
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let shuffle: &[u8; 32] = &ENCODE_SHUFFLES[mask as usize];
    let offset: uint8x16_t = vdupq_n_u8(offset);
    store(target, vqtbl3q_u8(encoded, vaddq_u8(load(shuffle), offset)));
    let second: uint8x16_t = vqtbl3q_u8(encoded, vaddq_u8(load(&shuffle[16..]), offset));
    store(&mut target[16..], second);
    8 + 2 * mask.count_ones() as usize
}

/// The 16 chars of a block, the 16 chars after each of them & the 16 chars after those.
#[derive(Copy, Clone)]
struct Window {
    chars: uint8x16_t,
    next: uint8x16_t,
    after_next: uint8x16_t,
}

/// Loads the `Window` at the start of the `data`.
///
/// # Note
/// - The `data` must have at least 18 bytes.
#[inline]
#[target_feature(enable = "neon")]
fn window(data: &[u8]) -> Window {
    Window {
        chars: load(data),
        next: load(&data[1..]),
        after_next: load(&data[2..]),
    }
}

/// Checks which of the 16 `chars` are hex chars in either case, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn is_hex(chars: uint8x16_t) -> uint8x16_t {
    let digit: uint8x16_t = vcltq_u8(vsubq_u8(chars, vdupq_n_u8(b'0')), vdupq_n_u8(10));
    let lower: uint8x16_t = vorrq_u8(chars, vdupq_n_u8(0x20));
    let letter: uint8x16_t = vcltq_u8(vsubq_u8(lower, vdupq_n_u8(b'a')), vdupq_n_u8(6));
    vorrq_u8(digit, letter)
}

/// Checks which of the 16 `chars` are hex chars in the case of the `letter` A, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn is_canonical_hex(chars: uint8x16_t, letter: uint8x16_t) -> uint8x16_t {
    let digit: uint8x16_t = vcltq_u8(vsubq_u8(chars, vdupq_n_u8(b'0')), vdupq_n_u8(10));
    vorrq_u8(digit, vcltq_u8(vsubq_u8(chars, letter), vdupq_n_u8(6)))
}

/// Decodes the bytes of the escapes of the `window`, like `Hex::decode_byte` decodes them.
#[inline]
#[target_feature(enable = "neon")]
fn escaped_bytes(window: Window) -> uint8x16_t {
    let high: uint8x16_t = vandq_u8(window.next, vdupq_n_u8(0x0F));
    let high: uint8x16_t = vmlaq_u8(high, vshrq_n_u8::<6>(window.next), vdupq_n_u8(9));
    let low: uint8x16_t = vandq_u8(window.after_next, vdupq_n_u8(0x0F));
    let low: uint8x16_t = vmlaq_u8(low, vshrq_n_u8::<6>(window.after_next), vdupq_n_u8(9));
    vorrq_u8(vshlq_n_u8::<4>(high), low)
}

/// Checks which chars of the `window` start an escape, as `0xFF` lanes.
#[inline]
#[target_feature(enable = "neon")]
fn escapes(window: Window) -> uint8x16_t {
    let percents: uint8x16_t = vceqq_u8(window.chars, vdupq_n_u8(b'%'));
    let hex: uint8x16_t = vandq_u8(is_hex(window.next), is_hex(window.after_next));
    vandq_u8(percents, hex)
}

/// Counts the escapes in the `data`.
///
/// Returns the number of `data` bytes counted & the number of escapes in them.
#[inline]
pub(crate) fn count_escape_blocks(data: &[u8]) -> (usize, usize) {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { count_escape_blocks_neon(data) }
}

/// The `count_escape_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn count_escape_blocks_neon(data: &[u8]) -> (usize, usize) {
    let (counted, count): (usize, usize) = count_full_escape_blocks(data);
    let tail: [u8; 34] = padded(&data[counted..]);
    let tail_count: usize = count_full_escape_blocks(&tail[..tail_len(data, counted)]).1;
    (data.len(), count + tail_count)
}

/// Counts the escapes in the full 16-byte blocks of the `data`, which have the 2 chars after them.
///
/// Returns the number of `data` bytes counted & the number of escapes in them.
#[inline]
#[target_feature(enable = "neon")]
fn count_full_escape_blocks(data: &[u8]) -> (usize, usize) {
    let (mut start, mut count): (usize, usize) = (0, 0);
    while start + 18 <= data.len() {
        count += lane_count(escapes(window(&data[start..])));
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
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { decode_blocks_neon(percent, data, target) }
}

/// The `decode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon(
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
    plus: uint8x16_t,
}

impl<const FORM: bool> Decoding<FORM> {
    //! Construction

    /// Creates the decoding of the `percent` config.
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(percent: &Percent) -> Self {
        Self {
            plus: vdupq_n_u8(percent.plus_xor()),
        }
    }
}

impl<const FORM: bool> Decoding<FORM> {
    //! Decoding

    /// Decodes the `data` into the `target`.
    ///
    /// Returns the number of `data` bytes decoded & the number of `target` bytes written.
    #[inline]
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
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
    #[target_feature(enable = "neon")]
    fn has_special(&self, blocks: &[u8; 50]) -> bool {
        let specials: uint8x16_t = [0, 16, 32].iter().fold(vdupq_n_u8(0), |specials, i| {
            let chars: uint8x16_t = load(&blocks[*i..]);
            let specials: uint8x16_t = vorrq_u8(specials, vceqq_u8(chars, vdupq_n_u8(b'%')));
            if FORM {
                vorrq_u8(specials, vceqq_u8(chars, vdupq_n_u8(b'+')))
            } else {
                specials
            }
        });
        vmaxvq_u8(specials) != 0
    }

    /// Decodes the chars of the `window` into the `target`, without the hex chars of the `carry` from the last block.
    ///
    /// Returns the length of the decoded chars & the carry for the next block.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_block(
        &self,
        window: Window,
        carry: u32,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let (values, keep, carry): (uint8x16_t, u32, u32) = self.decoded_values(window, carry);
        let len: usize = decode_half(values, keep as u8, 0, target);
        let len: usize = len + decode_half(values, (keep >> 8) as u8, 8, &mut target[len..]);
        (len, carry)
    }

    /// Decodes the first `lanes` chars of the `window` into the `target`, through a buffer with room for the extra bytes of the shuffles.
    ///
    /// Returns the length of the decoded chars & the carry for the next block.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_partial_block(
        &self,
        window: Window,
        carry: u32,
        lanes: usize,
        target: &mut [MaybeUninit<u8>],
    ) -> (usize, u32) {
        let (values, keep, carry): (uint8x16_t, u32, u32) = self.decoded_values(window, carry);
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
    #[target_feature(enable = "neon")]
    fn decoded_values(&self, window: Window, carry: u32) -> (uint8x16_t, u32, u32) {
        let escapes: uint8x16_t = escapes(window);
        let plain: uint8x16_t = if FORM {
            replace(window.chars, b'+', self.plus)
        } else {
            window.chars
        };
        let values: uint8x16_t = vbslq_u8(escapes, escaped_bytes(window), plain);
        let (low, high): (u8, u8) = lane_bits(escapes);
        let escape_bits: u32 = (low as u32) | ((high as u32) << 8);
        // The 2 hex chars after each escape are dropped, & they can be in the next block.
        let drops: u32 = (escape_bits << 1) | (escape_bits << 2) | carry;
        (values, !drops & 0xFFFF, drops >> 16)
    }
}

/// Writes the `values` of the 8 lanes from the `offset` into the `target`, by the `mask` of the kept lanes.
///
/// Returns the number of kept lanes.
#[inline]
#[target_feature(enable = "neon")]
fn decode_half(values: uint8x16_t, mask: u8, offset: u8, target: &mut [MaybeUninit<u8>]) -> usize {
    // SAFETY: The shuffle is 8 bytes.
    let shuffle: uint8x8_t = unsafe { vld1_u8(DECODE_SHUFFLES[mask as usize].as_ptr()) };
    let bytes: uint8x8_t = vqtbl1_u8(values, vadd_u8(shuffle, vdup_n_u8(offset)));
    // SAFETY: The slice is 8 bytes, which the index checks.
    unsafe { vst1_u8(target[..8].as_mut_ptr().cast::<u8>(), bytes) };
    mask.count_ones() as usize
}

/// Checks if the `data` is valid with the `percent` config.
///
/// Returns the number of `data` bytes checked, or `None` if a char is invalid.
#[inline]
pub(crate) fn valid_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { check_blocks_neon(percent, data, false) }
}

/// Checks if the `data` is canonical with the `percent` config.
///
/// Returns the number of `data` bytes checked, or `None` if a char is not canonical.
#[inline]
pub(crate) fn canonical_blocks(percent: &Percent, data: &[u8]) -> Option<usize> {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { check_blocks_neon(percent, data, true) }
}

/// The `valid_blocks` & `canonical_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn check_blocks_neon(percent: &Percent, data: &[u8], canonical: bool) -> Option<usize> {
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
    letter: uint8x16_t,
    canonical: bool,
}

impl Checks {
    //! Construction

    /// Creates the checks of the `percent` config, which check if the chars are `canonical` or only valid.
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(percent: &Percent, canonical: bool) -> Self {
        Self {
            valid: classes(percent.valid_bits()),
            pass: classes(percent.pass_bits()),
            letter: vdupq_n_u8(percent.hex().chars()[10]),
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
    #[target_feature(enable = "neon")]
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
    #[inline]
    #[target_feature(enable = "neon")]
    fn check(&self, window: Window) -> bool {
        let escapes: uint8x16_t = if self.canonical {
            self.canonical_escapes(window)
        } else {
            escapes(window)
        };
        vminvq_u8(vorrq_u8(pass(self.valid, window.chars), escapes)) != 0
    }

    /// Checks which chars of the `window` start a canonical escape, as `0xFF` lanes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn canonical_escapes(&self, window: Window) -> uint8x16_t {
        let percents: uint8x16_t = vceqq_u8(window.chars, vdupq_n_u8(b'%'));
        let hex: uint8x16_t = vandq_u8(
            is_canonical_hex(window.next, self.letter),
            is_canonical_hex(window.after_next, self.letter),
        );
        // An escape is canonical if its byte needs encoding.
        let needs: uint8x16_t = vmvnq_u8(pass(self.pass, escaped_bytes(window)));
        vandq_u8(vandq_u8(percents, hex), needs)
    }
}
