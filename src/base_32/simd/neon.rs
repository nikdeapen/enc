use crate::base_32::Base32;
use core::arch::aarch64::{
    int8x16_t, int16x8_t, uint8x16_t, uint8x16x2_t, uint8x16x4_t, uint16x8_t, vaddq_u8, vandq_u8,
    vdupq_n_u8, vget_low_u8, vgetq_lane_u16, vld1q_s8, vld1q_s16, vld1q_u8, vld1q_u8_x2,
    vld1q_u8_x4, vorrq_u8, vqtbl1q_u8, vqtbl2q_u8, vqtbl4q_u8, vreinterpretq_u8_u16,
    vreinterpretq_u16_u8, vshlq_u8, vshlq_u16, vshrq_n_u8, vst1_u8, vst1q_u8, vst1q_u8_x4,
    vuzp1q_u8,
};
use core::mem::MaybeUninit;

/// The shuffles of 2 groups of 5 bytes into 16-bit lanes, one per char.
///
/// # Note
/// - Each lane gets the 2 bytes that hold the bits of its char.
/// - The bytes of each lane are in big-endian order. So the earlier byte is the high byte.
/// - The bits of the 8th char of a group are all in its 5th byte. So its lane holds that byte
///   twice.
static GROUP_SHUFFLES: [[u8; 16]; 2] = [
    [1, 0, 1, 0, 2, 1, 2, 1, 3, 2, 4, 3, 4, 3, 4, 4],
    [6, 5, 6, 5, 7, 6, 7, 6, 8, 7, 9, 8, 9, 8, 9, 9],
];

/// The shifts of the lanes from the `GROUP_SHUFFLES`.
///
/// # Note
/// - They put the bits of their chars at the bottom. They are negated for right shifts.
static VALUE_SHIFTS: [i16; 8] = [-11, -6, -9, -4, -7, -10, -5, -8];

/// The shuffles of the 5-bit values of 2 groups into 3 parts of the 10 bytes they decode as.
///
/// # Note
/// - Each byte is the 3 parts shifted by the `BYTE_SHIFTS` and combined.
/// - The unused parts are `0`.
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

/// The shifts of the 3 parts from the `BYTE_SHUFFLES`. The negative ones shift to the right.
static BYTE_SHIFTS: [[i8; 16]; 3] = [
    [3, 6, 4, 7, 5, 3, 6, 4, 7, 5, 0, 0, 0, 0, 0, 0],
    [-2, 1, -1, 2, 0, -2, 1, -1, 2, 0, 0, 0, 0, 0, 0, 0],
    [0, -4, 0, -3, 0, 0, -4, 0, -3, 0, 0, 0, 0, 0, 0, 0],
];

/// The constants to encode groups with a config.
#[must_use]
#[derive(Copy, Clone)]
struct Encoding {
    chars: uint8x16x2_t,
    shuffles: [uint8x16_t; 2],
    end_shuffles: [uint8x16_t; 2],
    shifts: int16x8_t,
}

/// The constants to decode groups with a config.
///
/// # Note
/// - The chars are decoded with the lookup if `LOOKUP`.
#[must_use]
#[derive(Copy, Clone)]
struct Decoding<const LOOKUP: bool> {
    shifts: uint8x16_t,
    lookup: uint8x16x4_t,
    byte_shuffles: [uint8x16_t; 3],
    byte_shifts: [int8x16_t; 3],
}

impl Encoding {
    //! Construction

    /// Creates the [Encoding].
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(base_32: &Base32) -> Self {
        // SAFETY: The chars are 32 bytes and the shuffles are 16 bytes each.
        // The shifts are 8 lanes.
        let (chars, shuffles, shifts): (uint8x16x2_t, [uint8x16_t; 2], int16x8_t) = unsafe {
            (
                vld1q_u8_x2(base_32.chars().as_ptr()),
                GROUP_SHUFFLES.map(|shuffle: [u8; 16]| vld1q_u8(shuffle.as_ptr())),
                vld1q_s16(VALUE_SHIFTS.as_ptr()),
            )
        };
        // The last load of a block starts 6 bytes before its last 2 groups.
        let end_shuffles: [uint8x16_t; 2] =
            shuffles.map(|shuffle: uint8x16_t| vaddq_u8(shuffle, vdupq_n_u8(6)));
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

    /// Encodes 2 groups of bytes as 16 chars.
    ///
    /// # Note
    /// - The `shuffles` pick the groups from the `bytes`.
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

    /// Encodes a block of 8 groups.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_block(&self, block: &[u8; 40], target: &mut [MaybeUninit<u8>; 64]) {
        // SAFETY: The loads are 16 bytes from 0, 10, 20 and 24. So they end in the `block`.
        let bytes: [uint8x16_t; 4] = unsafe {
            let block: *const u8 = block.as_ptr();
            [block, block.add(10), block.add(20), block.add(24)]
                .map(|bytes: *const u8| vld1q_u8(bytes))
        };
        let chars: uint8x16x4_t = uint8x16x4_t(
            self.encode_groups(bytes[0], self.shuffles),
            self.encode_groups(bytes[1], self.shuffles),
            self.encode_groups(bytes[2], self.shuffles),
            self.encode_groups(bytes[3], self.end_shuffles),
        );
        // SAFETY: The `target` is 64 bytes.
        unsafe { vst1q_u8_x4(target.as_mut_ptr().cast::<u8>(), chars) };
    }

    /// Encodes the rest of the full groups 2 at a time and gets how many bytes are encoded in all.
    ///
    /// # Note
    /// - The rest starts after the `encoded` bytes.
    /// - The `data` must have at least 16 bytes.
    /// - This lets the last group be encoded with the group before it.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_rest(&self, data: &[u8], encoded: usize, target: &mut [MaybeUninit<u8>]) -> usize {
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

    /// Encodes the 2 groups at an index into the first 16 bytes of the target.
    ///
    /// # Note
    /// - The `data` must have at least 16 bytes. The groups are loaded as 16 bytes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn encode_10_bytes(&self, data: &[u8], start: usize, target: &mut [MaybeUninit<u8>]) {
        // The load starts earlier near the end of the `data`.
        // The shuffles skip the extra bytes.
        let load: usize = start.min(data.len() - 16);
        let skip: uint8x16_t = vdupq_n_u8((start - load) as u8);
        // SAFETY: The load is 16 bytes from at least 16 bytes before the end of the `data`.
        let bytes: uint8x16_t = unsafe { vld1q_u8(data[load..load + 16].as_ptr()) };
        let shuffles: [uint8x16_t; 2] = self
            .shuffles
            .map(|shuffle: uint8x16_t| vaddq_u8(shuffle, skip));
        let chars: uint8x16_t = self.encode_groups(bytes, shuffles);
        // SAFETY: The 2 groups encode as 16 bytes. The slice checks that the `target` has them.
        unsafe { vst1q_u8(target[..16].as_mut_ptr().cast::<u8>(), chars) };
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Construction

    /// Creates the [Decoding].
    #[inline]
    #[target_feature(enable = "neon")]
    fn new(base_32: &Base32) -> Self {
        let shifts: [u8; 16] = base_32.shifts();
        // SAFETY: The lookup is 64 bytes. Every other table is 16 bytes.
        unsafe {
            Self {
                shifts: vld1q_u8(shifts.as_ptr()),
                lookup: vld1q_u8_x4(base_32.lookup().as_ptr()),
                byte_shuffles: BYTE_SHUFFLES.map(|shuffle: [u8; 16]| vld1q_u8(shuffle.as_ptr())),
                byte_shifts: BYTE_SHIFTS.map(|shifts: [i8; 16]| vld1q_s8(shifts.as_ptr())),
            }
        }
    }
}

impl<const LOOKUP: bool> Decoding<LOOKUP> {
    //! Decoding

    /// Decodes 2 groups of chars into the first 10 bytes.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_groups(&self, chars: uint8x16_t) -> uint8x16_t {
        let values: uint8x16_t = self.values(chars);
        let first: uint8x16_t = self.byte_part(values, 0);
        let second: uint8x16_t = self.byte_part(values, 1);
        vorrq_u8(vorrq_u8(first, second), self.byte_part(values, 2))
    }

    /// Decodes 16 chars as 5-bit values.
    ///
    /// # Note
    /// - Chars decode like [Base32::decode_char]. So invalid data decodes the same as with the
    ///   scalar decoding.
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

    /// Gets a part of the bytes that 5-bit values decode as.
    #[inline]
    #[target_feature(enable = "neon")]
    fn byte_part(&self, values: uint8x16_t, part: usize) -> uint8x16_t {
        let part_values: uint8x16_t = vqtbl1q_u8(values, self.byte_shuffles[part]);
        vshlq_u8(part_values, self.byte_shifts[part])
    }

    /// Decodes the rest of the full groups 2 at a time and gets how many chars are decoded in all.
    ///
    /// # Note
    /// - The rest starts after the `decoded` chars.
    /// - The `data` must have at least 16 chars.
    /// - This lets the last group be decoded with the group before it.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_rest(&self, data: &[u8], decoded: usize, target: &mut [MaybeUninit<u8>]) -> usize {
        let end: usize = data.len() / 8 * 8;
        let mut start: usize = decoded;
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

    /// Decodes the first 2 groups into the first 10 bytes of the target.
    #[inline]
    #[target_feature(enable = "neon")]
    fn decode_16_chars(&self, chars: &[u8], target: &mut [MaybeUninit<u8>]) {
        // SAFETY: The slice checks that there are 16 `chars`.
        let bytes: uint8x16_t = self.decode_groups(unsafe { vld1q_u8(chars[..16].as_ptr()) });
        let target: &mut [MaybeUninit<u8>] = &mut target[..10];
        // SAFETY: The `target` has 10 bytes.
        // That is the 8-byte store and the unaligned 2-byte write after it.
        unsafe {
            vst1_u8(target.as_mut_ptr().cast::<u8>(), vget_low_u8(bytes));
            let last: u16 = vgetq_lane_u16::<4>(vreinterpretq_u16_u8(bytes));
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
    if data.len() < 16 {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe { encode_blocks_neon(base_32, data, target) }
}

/// The NEON implementation of [encode_blocks].
#[inline]
#[target_feature(enable = "neon")]
fn encode_blocks_neon(base_32: &Base32, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let encoding: Encoding = Encoding::new(base_32);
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
    if data.len() < 16 {
        return 0;
    }
    // SAFETY: The `cfg` on this module checks that NEON is enabled for the whole build.
    unsafe {
        if base_32.alphabet().is_lookup() {
            decode_blocks_neon::<true>(base_32, data, target)
        } else {
            decode_blocks_neon::<false>(base_32, data, target)
        }
    }
}

/// The NEON implementation of [decode_blocks].
///
/// # Note
/// - The chars are decoded with the lookup if `LOOKUP`.
#[inline]
#[target_feature(enable = "neon")]
fn decode_blocks_neon<const LOOKUP: bool>(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> usize {
    let decoding: Decoding<LOOKUP> = Decoding::new(base_32);
    let blocks: &[[u8; 16]] = data.as_chunks::<16>().0;
    // Each block is stored as 16 bytes.
    // So the blocks without room for that are left for [Decoding::decode_rest].
    let count: usize = blocks.len().min(target.len().saturating_sub(6) / 10);
    for (i, block) in blocks[..count].iter().enumerate() {
        // SAFETY: The `block` is 16 bytes.
        let bytes: uint8x16_t = decoding.decode_groups(unsafe { vld1q_u8(block.as_ptr()) });
        // SAFETY: The store ends at `i * 10 + 16`. That is at most `count * 10 + 6`.
        // So it's in the `target`.
        unsafe { vst1q_u8(target.as_mut_ptr().add(i * 10).cast::<u8>(), bytes) };
    }
    decoding.decode_rest(data, count * 16, target)
}
