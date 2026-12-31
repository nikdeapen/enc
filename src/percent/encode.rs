use crate::percent::Percent;
use crate::percent::simd::{MIN_ENCODE_LEN, count_blocks, encode_blocks};
use core::mem::MaybeUninit;

/// Counts the bytes of the `data` that need encoding with the `percent` config.
#[inline]
pub(crate) fn encoded_count(percent: &Percent, data: &[u8]) -> usize {
    // The scalar code is faster for short data, since the SIMD code has a fixed cost.
    if data.len() < MIN_ENCODE_LEN {
        count_scalar(percent, data)
    } else {
        count_simd(percent, data)
    }
}

/// Counts the bytes of the `data` that need encoding with SIMD, then the rest one byte at a time.
#[inline(always)]
fn count_simd(percent: &Percent, data: &[u8]) -> usize {
    let (counted, count): (usize, usize) = count_blocks(percent, data);
    count + count_scalar(percent, &data[counted..])
}

/// Counts the bytes of the `rest` of the data that need encoding, one byte at a time.
#[inline(always)]
fn count_scalar(percent: &Percent, rest: &[u8]) -> usize {
    rest.iter().filter(|c| percent.is_escaped(**c)).count()
}

/// Encodes the `data` into the `target` with the `percent` config.
///
/// # Note
/// - The `target` length must be exactly the encoded length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(percent: &Percent, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    // The scalar code is faster for short data, since the SIMD code has a fixed cost.
    if data.len() < MIN_ENCODE_LEN {
        encode_scalar(percent, data, target);
    } else {
        encode_simd(percent, data, target);
    }
}

/// Encodes the `data` into the `target` with SIMD, and then the rest one byte at a time.
#[inline(always)]
fn encode_simd(percent: &Percent, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (encoded, written): (usize, usize) = encode_blocks(percent, data, target);
    encode_scalar(percent, &data[encoded..], &mut target[written..]);
}

/// Encodes the `rest` of the data into the `target` one byte at a time.
#[inline(always)]
fn encode_scalar(percent: &Percent, rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    let chars: &[u8; 16] = percent.hex().chars();
    let mut rest: &[u8] = rest;
    let mut t: usize = 0;
    // Each byte is written as 3 bytes without a branch.
    // The next byte writes over the extra bytes of a char that is not encoded.
    while let (Some((c, next)), Some(out)) =
        (rest.split_first(), target[t..].first_chunk_mut::<3>())
    {
        let needs: bool = percent.is_escaped(*c);
        let first: u8 = if needs { b'%' } else { percent.plain_char(*c) };
        *out = [
            first,
            chars[(*c >> 4) as usize],
            chars[(*c & 0x0F) as usize],
        ]
        .map(MaybeUninit::new);
        t += 1 + 2 * needs as usize;
        rest = next;
    }

    // A `target` with fewer than 3 bytes left only has room for chars that are not encoded.
    for (target, c) in target[t..].iter_mut().zip(rest) {
        target.write(percent.plain_char(*c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Case;
    use crate::percent::SpecialSet;

    /// The configs to test.
    ///
    /// # Note
    /// - They are plain configs and form configs in both cases.
    /// - They have none, some and all of the special chars.
    const CONFIGS: [Percent; 5] = [
        Percent::UNRESERVED,
        Percent::new(SpecialSet::EMPTY, Case::Lower),
        Percent::new(
            SpecialSet::from_chars(b" !\"#$&'()*+,-./:;<=>?@[\\]^_`{|}~"),
            Case::Upper,
        ),
        Percent::FORM,
        Percent::new_form(SpecialSet::EMPTY, Case::Lower),
    ];

    /// Gets data with runs of chars that are and are not encoded.
    ///
    /// # Note
    /// - Every SIMD block kind is coded with it.
    fn test_data() -> Vec<u8> {
        let mut seed: u32 = 1;
        let mut data: Vec<u8> = Vec::default();
        for run in 0..64 {
            let len: usize = (run * 7) % 40;
            for _ in 0..len {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                data.push(run_byte(run, (seed >> 16) as u8));
            }
        }
        data.extend(0..=255);
        data
    }

    /// Gets the byte of a run for a random byte.
    ///
    /// # Note
    /// - The runs are letters, any bytes and ASCII bytes.
    fn run_byte(run: usize, random: u8) -> u8 {
        match run % 3 {
            0 => b'a' + random % 26,
            1 => random,
            _ if random < 128 => random,
            _ => b'Z',
        }
    }

    /// Encodes the data as a vec.
    fn encoded(percent: &Percent, data: &[u8], scalar: bool) -> Vec<u8> {
        let len: usize = data.len() + encoded_count(percent, data) * 2;
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); len];
        if scalar {
            encode_scalar(percent, data, &mut target);
        } else {
            encode(percent, data, &mut target);
        }
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Checks that the data counts the same with SIMD as one byte at a time.
    fn assert_counts_like_scalar(percent: &Percent, data: &[u8]) {
        let expected: usize = count_scalar(percent, data);
        assert_eq!(
            encoded_count(percent, data),
            expected,
            "percent={percent:?} data={data:?}"
        );
    }

    /// Checks that the data encodes the same with SIMD as one byte at a time.
    fn assert_encodes_like_scalar(percent: &Percent, data: &[u8]) {
        let expected: Vec<u8> = encoded(percent, data, true);
        assert_eq!(
            encoded(percent, data, false),
            expected,
            "percent={percent:?} data={data:?}"
        );
    }

    #[test]
    fn counts_with_simd_like_one_byte_at_a_time() {
        let data: Vec<u8> = test_data();
        for percent in CONFIGS {
            for len in 0..=200 {
                for start in [0, 1, 7] {
                    assert_counts_like_scalar(&percent, &data[start..start + len]);
                }
            }
            let expected: usize = count_scalar(&percent, &data);
            assert_eq!(
                encoded_count(&percent, &data),
                expected,
                "percent={percent:?}"
            );
        }
    }

    #[test]
    fn encodes_with_simd_like_one_byte_at_a_time() {
        let data: Vec<u8> = test_data();
        for percent in CONFIGS {
            for len in 0..=200 {
                for start in [0, 1, 7] {
                    assert_encodes_like_scalar(&percent, &data[start..start + len]);
                }
            }
            let expected: Vec<u8> = encoded(&percent, &data, true);
            assert_eq!(
                encoded(&percent, &data, false),
                expected,
                "percent={percent:?}"
            );
        }
    }
}
