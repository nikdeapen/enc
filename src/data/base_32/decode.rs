use crate::base_32::{Alphabet, Base32};
use crate::data::base_32::simd::decode_blocks;
use core::mem::MaybeUninit;

/// The shifts from the chars of the standard alphabet in either case to their 5-bit values, by high nibble.
pub(crate) const STANDARD_SHIFTS: [u8; 16] = shifts(b'2' - 26, b'A');

/// The shifts from the chars of the extended hex alphabet in either case to their 5-bit values, by high nibble.
pub(crate) const HEX_SHIFTS: [u8; 16] = shifts(b'0', b'A' - 10);

/// Creates the shifts from the chars to their 5-bit values, by high nibble.
///
/// # Note
/// - The `digit` & `letter` are the chars of the value `0` in the rows of the digits & the uppercase letters.
/// - A char decodes as `(c + shifts[c >> 4]) & 0x1F`, so every char decodes the same on every target.
const fn shifts(digit: u8, letter: u8) -> [u8; 16] {
    let lower: u8 = letter + 0x20;
    let mut shifts: [u8; 16] = [0; 16];
    shifts[3] = digit.wrapping_neg();
    shifts[4] = letter.wrapping_neg();
    shifts[5] = letter.wrapping_neg();
    shifts[6] = lower.wrapping_neg();
    shifts[7] = lower.wrapping_neg();
    shifts
}

/// Gets the length of `len` unpadded chars decoded.
///
/// # Note
/// - The `len` must not be 1, 3 or 6 more than a multiple of 8.
#[inline(always)]
pub(crate) const fn decoded_len(len: usize) -> usize {
    len / 8 * 5 + len % 8 * 5 / 8
}

/// Decodes the unpadded `data` into the `target` with the `base_32` config.
///
/// # Note
/// - The `data` length must not be 1, 3 or 6 more than a multiple of 8.
/// - The `target` length must be exactly the decoded length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn decode(base_32: &Base32, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert!(!matches!(data.len() % 8, 1 | 3 | 6));
    debug_assert_eq!(target.len(), decoded_len(data.len()));

    let decoded: usize = decode_blocks(base_32, data, target);
    let values: &[u8; 256] = match base_32.alphabet() {
        Alphabet::Standard => &STANDARD_VALUES,
        Alphabet::Hex => &HEX_VALUES,
    };
    decode_rest(
        values,
        &data[decoded..],
        &mut target[decoded_len(decoded)..],
    );
}

/// The values of every char in the standard alphabet, so the scalar decoding doesn't compute them.
static STANDARD_VALUES: [u8; 256] = values(&Base32::STANDARD);

/// The values of every char in the extended hex alphabet, so the scalar decoding doesn't compute them.
static HEX_VALUES: [u8; 256] = values(&Base32::HEX);

/// Gets the values of every char in the alphabet of the `base_32` config.
const fn values(base_32: &Base32) -> [u8; 256] {
    let mut values: [u8; 256] = [0; 256];
    let mut c: usize = 0;
    while c < 256 {
        values[c] = base_32.decode_char(c as u8);
        c += 1;
    }
    values
}

/// Decodes the unpadded `rest` of the data into the `target` one group at a time, with the char `values`.
#[inline(always)]
fn decode_rest(values: &[u8; 256], rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (groups, last): (&[[u8; 8]], &[u8]) = rest.as_chunks::<8>();
    let (group_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(groups.len() * 5);
    for (group, target) in groups.iter().zip(group_targets.as_chunks_mut::<5>().0) {
        *target = decode_group(group.map(|c| values[c as usize])).map(MaybeUninit::new);
    }
    if last.is_empty() {
        return;
    }

    // The missing chars are filled with the value `0`, which doesn't change the decoded bytes.
    let mut group: [u8; 8] = [0; 8];
    for (value, c) in group.iter_mut().zip(last) {
        *value = values[*c as usize];
    }
    for (target, b) in last_target.iter_mut().zip(decode_group(group)) {
        target.write(b);
    }
}

/// Decodes the 8 5-bit `values` of a group as 5 bytes.
#[inline(always)]
fn decode_group(values: [u8; 8]) -> [u8; 5] {
    let bits: u64 = values
        .iter()
        .fold(0, |bits, value| (bits << 5) | *value as u64);
    let [_, _, _, a, b, c, d, e]: [u8; 8] = bits.to_be_bytes();
    [a, b, c, d, e]
}

#[cfg(test)]
mod tests {
    use crate::base_32::{Alphabet, Base32, Case};
    use crate::data::base_32::decode::{
        HEX_VALUES, STANDARD_VALUES, decode, decode_rest, decoded_len, values,
    };
    use core::mem::MaybeUninit;

    /// The configs to test: both alphabets in both cases.
    const CONFIGS: [Base32; 3] = [
        Base32::STANDARD,
        Base32::HEX,
        Base32::new(Alphabet::Standard, Case::Lower, None).unwrap(),
    ];

    /// Decodes the unpadded `data` with the `base_32` config.
    fn decoded(base_32: &Base32, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(data.len())];
        decode(base_32, data, &mut target);
        target.iter().map(|b| unsafe { b.assume_init() }).collect()
    }

    /// Decodes the unpadded `data` one group at a time with the `base_32` config.
    fn expected(base_32: &Base32, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(data.len())];
        decode_rest(&values(base_32), data, &mut target);
        target.iter().map(|b| unsafe { b.assume_init() }).collect()
    }

    #[test]
    fn static_values() {
        for c in 0u8..=255 {
            let standard: u8 = Base32::STANDARD.decode_char(c);
            let hex: u8 = Base32::HEX.decode_char(c);
            assert_eq!(STANDARD_VALUES[c as usize], standard, "c={c:#04X}");
            assert_eq!(HEX_VALUES[c as usize], hex, "c={c:#04X}");
        }
    }

    #[test]
    fn decode_char() {
        for base_32 in CONFIGS {
            for (value, c) in base_32.chars().iter().enumerate() {
                for c in [c.to_ascii_uppercase(), c.to_ascii_lowercase()] {
                    assert_eq!(
                        base_32.decode_char(c),
                        value as u8,
                        "base_32={base_32:?} c={c:#04X}"
                    );
                }
            }
        }
    }

    #[test]
    fn fn_decode() {
        // Every byte value is in the data, so the SIMD decoding must match the scalar one for invalid data too.
        let mut seed: u32 = 1;
        let random: Vec<u8> = (0..1024)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .chain(0..=255)
            .collect();
        for base_32 in CONFIGS {
            let mut valid: Vec<u8> = vec![0; base_32.encoded_len(&random)];
            base_32.encode_to_slice(&random, &mut valid).unwrap();
            for data in [random.as_slice(), valid.as_slice()] {
                // Every length up to a few blocks, so every SIMD block count & every tail length is decoded.
                for len in (0..=200).filter(|len| !matches!(len % 8, 1 | 3 | 6)) {
                    for start in [0, 1, 7] {
                        let data: &[u8] = &data[start..start + len];
                        assert_eq!(
                            decoded(&base_32, data),
                            expected(&base_32, data),
                            "base_32={base_32:?} data={data:?}"
                        );
                    }
                }
                let data: &[u8] = &data[..data.len() / 8 * 8];
                assert_eq!(
                    decoded(&base_32, data),
                    expected(&base_32, data),
                    "base_32={base_32:?}"
                );
            }
        }
    }
}
