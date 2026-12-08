use crate::base_32::Base32;
use crate::data::base_32::simd::{HIGH_NIBBLE_BITS, canonical_low_bits, valid_low_bits};
use crate::data::util::{copy_short, read_short};
use core::arch::aarch64::{
    int8x16_t, int16x8_t, uint8x16_t, uint8x16x2_t, uint8x16x4_t, uint16x8_t, uint64x1_t, vaddq_u8,
    vandq_u8, vcombine_u64, vcreate_u64, vdupq_n_u8, vld1q_s8, vld1q_s16, vld1q_u8, vld1q_u8_x2,
    vld1q_u8_x4, vminq_u8, vminvq_u8, vorrq_u8, vqtbl1q_u8, vqtbl2q_u8, vqtbl4q_u8,
    vreinterpretq_u8_u16, vreinterpretq_u8_u64, vreinterpretq_u16_u8, vshlq_u8, vshlq_u16,
    vshrq_n_u8, vst1q_u8, vst1q_u8_x4, vuzp1q_u8,
};
use core::mem::MaybeUninit;

/// The shuffles of 2 groups of 5 bytes into 16-bit lanes, one per char, with the 2 bytes that hold the bits of the char.
///
/// # Note
/// - The bytes of each lane are in big-endian order, so the earlier byte is the high byte.
/// - The bits of the 8th char of a group are all in its 5th byte, so its lane holds that byte twice.
static GROUP_SHUFFLES: [[u8; 16]; 2] = [
    [1, 0, 1, 0, 2, 1, 2, 1, 3, 2, 4, 3, 4, 3, 4, 4],
    [6, 5, 6, 5, 7, 6, 7, 6, 8, 7, 9, 8, 9, 8, 9, 9],
];

/// The shifts of the lanes from the `GROUP_SHUFFLES` that put the bits of their chars at the bottom, negated for right shifts.
static VALUE_SHIFTS: [i16; 8] = [-11, -6, -9, -4, -7, -10, -5, -8];

/// The shuffles of the 5-bit values of 2 groups into the 10 bytes they decode as, as 3 parts.
///
/// # Note
/// - Each byte is the 3 parts shifted by the `BYTE_SHIFTS` & combined, with the unused parts as `0`.
static BYTE_SHUFFLES: [[u8; 16]; 3] = [
    [
        0, 1, 3, 4, 6, 8, 9, 11, 12, 14, 255, 255, 255, 255, 255, 255,
    ],
    [
        1, 2, 4, 5, 7, 9, 10, 12, 13, 15, 255, 255, 255, 255, 255, 255,
    ],
    [
        255, 3, 255, 6, 255, 255, 11, 255, 14, 255, 255, 255, 255, 255, 255, 255,
    ],
];

/// The shifts of the 3 parts from the `BYTE_SHUFFLES`, with the negative shifts to the right.
static BYTE_SHIFTS: [[i8; 16]; 3] = [
    [3, 6, 4, 7, 5, 3, 6, 4, 7, 5, 0, 0, 0, 0, 0, 0],
    [-2, 1, -1, 2, 0, -2, 1, -1, 2, 0, 0, 0, 0, 0, 0, 0],
    [0, -4, 0, -3, 0, 0, -4, 0, -3, 0, 0, 0, 0, 0, 0, 0],
];

/// The vectors to encode groups with a config.
#[derive(Copy, Clone)]
struct Encoding {
    chars: uint8x16x2_t,
    shuffles: [uint8x16_t; 2],
    end_shuffles: [uint8x16_t; 2],
    shifts: int16x8_t,
}

impl Encoding {
    //! Construction

    /// Creates the vectors to encode groups with the `base_32` config.
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(base_32: &Base32) -> Self {
        // SAFETY: The chars are 32 bytes, the shuffles are 16 bytes each, & the shifts are 8 lanes.
        let (chars, shuffles, shifts): (uint8x16x2_t, [uint8x16_t; 2], int16x8_t) = unsafe {
            (
                vld1q_u8_x2(base_32.chars().as_ptr()),
                GROUP_SHUFFLES.map(|shuffle| vld1q_u8(shuffle.as_ptr())),
                vld1q_s16(VALUE_SHIFTS.as_ptr()),
            )
        };
        // The last load of a block starts 6 bytes before its last 2 groups.
        let end_shuffles: [uint8x16_t; 2] =
            shuffles.map(|shuffle| vaddq_u8(shuffle, vdupq_n_u8(6)));
        Self {
            chars,
            shuffles,
            end_shuffles,
            shifts,
        }
    }
}

impl Encoding {
    //! Encoding

    /// Encodes the 2 groups the `shuffles` pick from the `bytes` as 16 chars.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_groups(&self, bytes: uint8x16_t, shuffles: [uint8x16_t; 2]) -> uint8x16_t {
        let first: uint16x8_t = vreinterpretq_u16_u8(vqtbl1q_u8(bytes, shuffles[0]));
        let second: uint16x8_t = vreinterpretq_u16_u8(vqtbl1q_u8(bytes, shuffles[1]));
        let first: uint8x16_t = vreinterpretq_u8_u16(vshlq_u16(first, self.shifts));
        let second: uint8x16_t = vreinterpretq_u8_u16(vshlq_u16(second, self.shifts));
        // The low byte of each lane has the bits of its char at the bottom.
        let values: uint8x16_t = vandq_u8(vuzp1q_u8(first, second), vdupq_n_u8(0x1F));
        vqtbl2q_u8(self.chars, values)
    }

    /// Encodes the 8 groups of the `block` as 64 chars.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_block(&self, block: &[u8; 40]) -> [MaybeUninit<u8>; 64] {
        // SAFETY: The loads are 16 bytes from 0, 10, 20 & 24, so they end in the `block`.
        let bytes: [uint8x16_t; 4] = unsafe {
            let block: *const u8 = block.as_ptr();
            [block, block.add(10), block.add(20), block.add(24)].map(|bytes| vld1q_u8(bytes))
        };
        let chars: uint8x16x4_t = uint8x16x4_t(
            self.encode_groups(bytes[0], self.shuffles),
            self.encode_groups(bytes[1], self.shuffles),
            self.encode_groups(bytes[2], self.shuffles),
            self.encode_groups(bytes[3], self.end_shuffles),
        );
        let mut target: [MaybeUninit<u8>; 64] = [MaybeUninit::uninit(); 64];
        // SAFETY: The `target` is 64 bytes.
        unsafe { vst1q_u8_x4(target.as_mut_ptr().cast::<u8>(), chars) };
        target
    }

    /// Encodes the `rest` of the data after the blocks into the `target`, which fits its chars.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_rest(&self, rest: &[u8], target: &mut [MaybeUninit<u8>]) {
        let mut encoded: usize = 0;
        // Each 16-byte load holds 2 groups & 6 bytes past them, so the loop leaves fewer than 16 bytes for the tail.
        for (bytes, target) in rest
            .windows(16)
            .step_by(10)
            .zip(target.as_chunks_mut::<16>().0)
        {
            // SAFETY: The `bytes` are 16 bytes.
            let bytes: uint8x16_t = unsafe { vld1q_u8(bytes.as_ptr()) };
            let chars: uint8x16_t = self.encode_groups(bytes, self.shuffles);
            // SAFETY: The `target` is 16 bytes.
            unsafe { vst1q_u8(target.as_mut_ptr().cast::<u8>(), chars) };
            encoded += 10;
        }
        self.encode_tail(&rest[encoded..], &mut target[encoded / 5 * 8..]);
    }

    /// Encodes the `tail` of the data, fewer than 16 bytes, into the `target`, which fits its chars.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) {
        debug_assert!(tail.len() < 16);

        // The bytes past the `tail` are zeros, which fill the last group like the scalar encoding fills it.
        let bytes: uint8x16_t = load_short(tail);
        // The 2nd half has the 3rd group, & the chars of the 4th group are past the `target`.
        let skip: uint8x16_t = vdupq_n_u8(10);
        let shuffles: [uint8x16_t; 2] = self.shuffles.map(|shuffle| vaddq_u8(shuffle, skip));
        let mut chars: [MaybeUninit<u8>; 32] = [MaybeUninit::uninit(); 32];
        // SAFETY: The `chars` are 32 bytes, which the 2 stores fill.
        unsafe {
            let first: uint8x16_t = self.encode_groups(bytes, self.shuffles);
            vst1q_u8(chars.as_mut_ptr().cast::<u8>(), first);
            let second: uint8x16_t = self.encode_groups(bytes, shuffles);
            vst1q_u8(chars.as_mut_ptr().add(16).cast::<u8>(), second);
        }
        copy_short(&chars[..target.len()], target);
    }
}

/// Encodes the `data` into the `target` with the `base_32` config, without padding.
///
/// Returns the number of `data` bytes encoded. (all of them)
///
/// # Note
/// - The `target` length must be exactly the unpadded encoded length.
#[inline]
pub(crate) fn encode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { encode_blocks_neon(base_32, data, target) }
}

/// The `encode_blocks` implementation, which needs NEON to call the intrinsics.
#[inline]
#[target_feature(enable = "neon")]
fn encode_blocks_neon(base_32: &Base32, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let encoding: Encoding = Encoding::new(base_32);
    let blocks: &[[u8; 40]] = data.as_chunks::<40>().0;
    for (block, target) in blocks.iter().zip(target.as_chunks_mut::<64>().0) {
        *target = encoding.encode_block(block);
    }
    let encoded: usize = blocks.len() * 40;
    encoding.encode_rest(&data[encoded..], &mut target[encoded / 5 * 8..]);
    data.len()
}

/// The vectors to decode groups with a config, which decodes its chars with its lookup if `LOOKUP`.
#[derive(Copy, Clone)]
struct Decoding<const LOOKUP: bool> {
    shifts: uint8x16_t,
    lookup: uint8x16x4_t,
    byte_shuffles: [uint8x16_t; 3],
    byte_shifts: [int8x16_t; 3],
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Construction

    /// Creates the vectors to decode groups with the `base_32` config.
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(base_32: &Base32) -> Self {
        let shifts: [u8; 16] = base_32.shifts();
        // SAFETY: The lookup is 64 bytes, & every other table is 16 bytes.
        unsafe {
            Self {
                shifts: vld1q_u8(shifts.as_ptr()),
                lookup: vld1q_u8_x4(base_32.lookup().as_ptr()),
                byte_shuffles: BYTE_SHUFFLES.map(|shuffle| vld1q_u8(shuffle.as_ptr())),
                byte_shifts: BYTE_SHIFTS.map(|shifts| vld1q_s8(shifts.as_ptr())),
            }
        }
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Decoding

    /// Decodes the 2 groups of the 16 `chars` as the first 10 bytes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_groups(&self, chars: uint8x16_t) -> uint8x16_t {
        let values: uint8x16_t = self.values(chars);
        let first: uint8x16_t = self.byte_part(values, 0);
        let second: uint8x16_t = self.byte_part(values, 1);
        vorrq_u8(vorrq_u8(first, second), self.byte_part(values, 2))
    }

    /// Decodes the 16 `chars` as 5-bit values.
    ///
    /// # Note
    /// - Each char is decoded like `Base32::decode_char` decodes it, so invalid data decodes the same as the scalar decoding.
    #[inline]
    #[target_feature(enable = "neon")]
    fn values(&self, chars: uint8x16_t) -> uint8x16_t {
        if LOOKUP {
            let letter: uint8x16_t = vshrq_n_u8::<1>(vandq_u8(chars, vdupq_n_u8(0x40)));
            let index: uint8x16_t = vorrq_u8(vandq_u8(chars, vdupq_n_u8(0x1F)), letter);
            vqtbl4q_u8(self.lookup, index)
        } else {
            let shifts: uint8x16_t = vqtbl1q_u8(self.shifts, vshrq_n_u8::<4>(chars));
            vandq_u8(vaddq_u8(chars, shifts), vdupq_n_u8(0x1F))
        }
    }

    /// Gets the `part` of the bytes the 5-bit `values` decode as.
    #[inline]
    #[target_feature(enable = "neon")]
    fn byte_part(&self, values: uint8x16_t, part: usize) -> uint8x16_t {
        let part_values: uint8x16_t = vqtbl1q_u8(values, self.byte_shuffles[part]);
        vshlq_u8(part_values, self.byte_shifts[part])
    }

    /// Decodes the `tail` of the data, at most 32 chars, into the `target`, which fits its bytes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_tail(&self, tail: &[u8], target: &mut [MaybeUninit<u8>]) {
        debug_assert!(tail.len() <= 32);

        // The bytes past the `tail` are zeros, which decode as `0`, so they don't change the bytes of the `tail`.
        let split: usize = tail.len().min(16);
        let chars: [uint8x16_t; 2] = [load_short(&tail[..split]), load_short(&tail[split..])];
        let mut bytes: [MaybeUninit<u8>; 32] = [MaybeUninit::uninit(); 32];
        // SAFETY: The `bytes` are 32 bytes, and the stores end at 16 & 26.
        unsafe {
            let first: uint8x16_t = self.decode_groups(chars[0]);
            vst1q_u8(bytes.as_mut_ptr().cast::<u8>(), first);
            let second: uint8x16_t = self.decode_groups(chars[1]);
            vst1q_u8(bytes.as_mut_ptr().add(10).cast::<u8>(), second);
        }
        copy_short(&bytes[..target.len()], target);
    }
}

/// Decodes the unpadded `data` into the `target` with the `base_32` config.
///
/// Returns the number of `data` bytes decoded. (all of them)
///
/// # Note
/// - The `target` length must be exactly the decoded length.
#[inline]
pub(crate) fn decode_blocks(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe {
        if base_32.alphabet().is_lookup() {
            decode_blocks_neon::<true>(base_32, data, target)
        } else {
            decode_blocks_neon::<false>(base_32, data, target)
        }
    }
}

/// The `decode_blocks` implementation, which needs NEON to call the intrinsics, & decodes the chars with lookups if `LOOKUP`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let decoding: Decoding<LOOKUP> = Decoding::new(base_32);
    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    // Each block is stored as 16 bytes, so the blocks without room for that are left for the tail, which has at most 24 chars.
    let count: usize = blocks.len().min(target.len().saturating_sub(6) / 10);
    for (i, block) in blocks[..count].iter().enumerate() {
        // SAFETY: The `block` is 16 bytes.
        let bytes: uint8x16_t = decoding.decode_groups(unsafe { vld1q_u8(block.as_ptr()) });
        // SAFETY: The store ends at `i * 10 + 16`, which is at most `count * 10 + 6`, so it's in the `target`.
        unsafe { vst1q_u8(target.as_mut_ptr().add(i * 10).cast::<u8>(), bytes) };
    }
    decoding.decode_tail(&data[count * 16..], &mut target[count * 10..]);
    data.len()
}

/// Checks if the full 64-byte blocks of the `data` are chars of the `base_32` config in either case.
///
/// Returns the number of `data` bytes checked, or `None` if a block has an invalid char.
#[inline]
pub(crate) fn valid_blocks(base_32: &Base32, data: &[u8]) -> Option<usize> {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { check_blocks_neon(valid_low_bits(base_32), data) }
}

/// Checks if the full 64-byte blocks of the `data` are chars of the `base_32` config in its case.
///
/// Returns the number of `data` bytes checked, or `None` if a block has a char that isn't canonical.
#[inline]
pub(crate) fn canonical_blocks(base_32: &Base32, data: &[u8]) -> Option<usize> {
    // SAFETY: NEON is enabled for the whole build, which the `cfg` on this module checks.
    unsafe { check_blocks_neon(canonical_low_bits(base_32), data) }
}

/// Checks if the full 64-byte blocks of the `data` are chars in the `low_bits`.
///
/// Returns the number of `data` bytes checked, or `None` if a block has a char that isn't.
#[inline]
#[target_feature(enable = "neon")]
fn check_blocks_neon(low_bits: &[u8; 16], data: &[u8]) -> Option<usize> {
    let blocks: &[[u8; 64]] = data.as_chunks::<64>().0;
    if blocks.is_empty() {
        return Some(0);
    }

    // SAFETY: Both tables are 16 bytes.
    let (low_bits, high_bits): (uint8x16_t, uint8x16_t) = unsafe {
        (
            vld1q_u8(low_bits.as_ptr()),
            vld1q_u8(HIGH_NIBBLE_BITS.as_ptr()),
        )
    };
    for block in blocks {
        // SAFETY: The `block` is 64 bytes.
        let chars: uint8x16x4_t = unsafe { vld1q_u8_x4(block.as_ptr()) };
        let valid: uint8x16_t = vminq_u8(
            vminq_u8(
                char_bits(low_bits, high_bits, chars.0),
                char_bits(low_bits, high_bits, chars.1),
            ),
            vminq_u8(
                char_bits(low_bits, high_bits, chars.2),
                char_bits(low_bits, high_bits, chars.3),
            ),
        );
        if vminvq_u8(valid) == 0 {
            return None;
        }
    }
    Some(blocks.len() * 64)
}

/// Gets the bits of each of the 16 `chars`, which are `0` for a char that isn't in the `low_bits`.
#[inline]
#[target_feature(enable = "neon")]
fn char_bits(low_bits: uint8x16_t, high_bits: uint8x16_t, chars: uint8x16_t) -> uint8x16_t {
    let low: uint8x16_t = vqtbl1q_u8(low_bits, vandq_u8(chars, vdupq_n_u8(0x0F)));
    let high: uint8x16_t = vqtbl1q_u8(high_bits, vshrq_n_u8::<4>(chars));
    vandq_u8(low, high)
}

/// Loads the `data`, at most 16 bytes, with zeros past it.
#[inline]
#[target_feature(enable = "neon")]
fn load_short(data: &[u8]) -> uint8x16_t {
    let value: u128 = read_short(data);
    let low: uint64x1_t = vcreate_u64(value as u64);
    let high: uint64x1_t = vcreate_u64((value >> 64) as u64);
    vreinterpretq_u8_u64(vcombine_u64(low, high))
}
