/// The bit of each high nibble, with no bit for the non-ASCII high nibbles.
pub(crate) static HIGH_NIBBLE_BITS: [u8; 16] =
    [1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0];

/// The bit of each lane in its half, so a mask of 16 lanes can be gathered into 2 bytes.
#[cfg(target_arch = "aarch64")]
pub(crate) static LANE_BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];

/// The unused index of a shuffle, for the bytes past the encoded chars, which are overwritten later.
pub(crate) const UNUSED: u8 = 0x80;

/// The shuffles that encode 8 bytes, by the mask of the bytes that need encoding.
///
/// # Note
/// - The 1st char of a byte that needs encoding is a `%`, & the 1st char of one that doesn't is the byte itself.
/// - A byte that needs encoding takes its 3 chars, & one that doesn't takes its 1st char.
/// - Each index picks from 3 vectors of 16 lanes: `0..16` for the 1st chars, `16..32` for the high hex chars & `32..48` for the low hex chars.
/// - The indices are for the first 8 lanes, so the last 8 lanes add `8` to them.
#[cfg(target_arch = "aarch64")]
pub(crate) static ENCODE_SHUFFLES: [[u8; 32]; 256] = encode_shuffles([0, 16, 32], [1, 1, 1]);

/// The shuffles that encode 8 bytes, by the mask of the bytes that need encoding.
///
/// # Note
/// - The 1st char of a byte that needs encoding is a `%`, & the 1st char of one that doesn't is the byte itself.
/// - A byte that needs encoding takes its 3 chars, & one that doesn't takes its 1st char.
/// - An index without the top bit picks from the 1st & high hex chars of the 8 lanes, which are interleaved.
/// - An index with the top bit picks from the low hex chars of the 8 lanes.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub(crate) static ENCODE_SHUFFLES: [[u8; 32]; 256] = encode_shuffles([0, 1, 0x80], [2, 2, 1]);

/// Creates the `ENCODE_SHUFFLES`, with the `starts` & `strides` of the indices of the 1st, high hex & low hex chars.
const fn encode_shuffles(starts: [u8; 3], strides: [u8; 3]) -> [[u8; 32]; 256] {
    let mut shuffles: [[u8; 32]; 256] = [[UNUSED; 32]; 256];
    let mut mask: usize = 0;
    while mask < 256 {
        let mut len: usize = 0;
        let mut lane: u8 = 0;
        while lane < 8 {
            let count: usize = if mask & (1 << lane) != 0 { 3 } else { 1 };
            let mut part: usize = 0;
            while part < count {
                shuffles[mask][len + part] = starts[part] + lane * strides[part];
                part += 1;
            }
            len += count;
            lane += 1;
        }
        mask += 1;
    }
    shuffles
}

/// The shuffles that pack the kept lanes of 8 lanes for decoding, by the mask of the kept lanes.
///
/// # Note
/// - The indices are for the first 8 lanes, so the last 8 lanes add `8` to them.
pub(crate) static DECODE_SHUFFLES: [[u8; 8]; 256] = decode_shuffles();

/// Creates the `DECODE_SHUFFLES`.
const fn decode_shuffles() -> [[u8; 8]; 256] {
    let mut shuffles: [[u8; 8]; 256] = [[UNUSED; 8]; 256];
    let mut mask: usize = 0;
    while mask < 256 {
        let mut len: usize = 0;
        let mut lane: u8 = 0;
        while lane < 8 {
            if mask & (1 << lane) != 0 {
                shuffles[mask][len] = lane;
                len += 1;
            }
            lane += 1;
        }
        mask += 1;
    }
    shuffles
}

#[cfg(test)]
mod tests {
    use crate::data::percent::simd::tables::{DECODE_SHUFFLES, ENCODE_SHUFFLES, UNUSED};

    #[test]
    #[cfg(target_arch = "aarch64")]
    fn encode_shuffles() {
        assert_eq!(ENCODE_SHUFFLES[0][..9], [0, 1, 2, 3, 4, 5, 6, 7, UNUSED]);
        assert_eq!(
            ENCODE_SHUFFLES[0b1000_0001][..13],
            [0, 16, 32, 1, 2, 3, 4, 5, 6, 7, 23, 39, UNUSED]
        );
        assert_eq!(ENCODE_SHUFFLES[0xFF][21..24], [7, 23, 39]);
        assert_eq!(ENCODE_SHUFFLES[0xFF][24..], [UNUSED; 8]);
    }

    #[test]
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    fn encode_shuffles() {
        assert_eq!(ENCODE_SHUFFLES[0][..9], [0, 2, 4, 6, 8, 10, 12, 14, UNUSED]);
        assert_eq!(
            ENCODE_SHUFFLES[0b1000_0001][..13],
            [0, 1, 0x80, 2, 4, 6, 8, 10, 12, 14, 15, 0x87, UNUSED]
        );
        assert_eq!(ENCODE_SHUFFLES[0xFF][21..24], [14, 15, 0x87]);
        assert_eq!(ENCODE_SHUFFLES[0xFF][24..], [UNUSED; 8]);
    }

    #[test]
    fn decode_shuffles() {
        assert_eq!(DECODE_SHUFFLES[0], [UNUSED; 8]);
        assert_eq!(
            DECODE_SHUFFLES[0b1010_0101],
            [0, 2, 5, 7, UNUSED, UNUSED, UNUSED, UNUSED]
        );
        assert_eq!(DECODE_SHUFFLES[0xFF], [0, 1, 2, 3, 4, 5, 6, 7]);
    }
}
