use crate::hex::Hex;
use crate::percent::Percent;
use crate::percent::simd::{MIN_DECODE_LEN, count_escape_blocks, decode_blocks};
use core::mem::MaybeUninit;

/// Checks if the `data` starts with an escape.
///
/// An escape is a `%` with 2 hex chars after it, in either case.
#[inline(always)]
pub(crate) const fn starts_with_escape(data: &[u8]) -> bool {
    matches!(*data, [b'%', a, b, ..] if Hex::UPPER.is_char(a) & Hex::UPPER.is_char(b))
}

/// Counts the escapes in the `data`.
///
/// # Note
/// - The hex chars of an escape can't be a `%`, so escapes never overlap.
/// - Each one can be found on its own.
#[inline]
pub(crate) fn escape_count(data: &[u8]) -> usize {
    // The scalar code is faster for short data, since the SIMD code has a fixed cost.
    if data.len() < MIN_DECODE_LEN {
        count_scalar(data)
    } else {
        count_simd(data)
    }
}

/// Counts the escapes in the `data` with SIMD, and then in the rest one byte at a time.
#[inline(always)]
fn count_simd(data: &[u8]) -> usize {
    let (counted, count): (usize, usize) = count_escape_blocks(data);
    count + count_scalar(&data[counted..])
}

/// Counts the escapes in the `rest` of the data, one byte at a time.
#[inline(always)]
fn count_scalar(rest: &[u8]) -> usize {
    (0..rest.len())
        .filter(|i| starts_with_escape(&rest[*i..]))
        .count()
}

/// Decodes the `data` into the `target` with the `percent` config.
///
/// Returns the length of the decoded data.
///
/// # Note
/// - The `target` must hold at least the decoded length.
/// - The decoded bytes are written to the start of the `target`, so it can start uninitialized.
#[inline]
pub(crate) fn decode(percent: &Percent, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    // The scalar code is faster for short data, since the SIMD code has a fixed cost.
    if data.len() < MIN_DECODE_LEN {
        decode_scalar(percent, data, target)
    } else {
        decode_simd(percent, data, target)
    }
}

/// Decodes the `data` into the `target` with SIMD, and then the rest one byte at a time.
///
/// Returns the length of the decoded data.
#[inline(always)]
fn decode_simd(percent: &Percent, data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let (decoded, written): (usize, usize) = decode_blocks(percent, data, target);
    written + decode_scalar(percent, &data[decoded..], &mut target[written..])
}

/// Decodes the `rest` of the data into the `target` one byte at a time.
///
/// Returns the length of the decoded data.
#[inline(always)]
fn decode_scalar(percent: &Percent, rest: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let mut rest: &[u8] = rest;
    let mut t: usize = 0;
    while let (Some(&[c, a, b]), Some(out)) = (rest.first_chunk::<3>(), target.get_mut(t)) {
        let escape: bool = (c == b'%') & Hex::UPPER.is_char(a) & Hex::UPPER.is_char(b);
        out.write(if escape {
            Hex::UPPER.decode_byte([a, b])
        } else {
            percent.plain_byte(c)
        });
        t += 1;
        rest = &rest[1 + 2 * escape as usize..];
    }

    // Fewer than 3 bytes can't hold an escape, so they decode as plain chars.
    debug_assert!(target.len() - t >= rest.len());
    for (target, c) in target[t..].iter_mut().zip(rest) {
        target.write(percent.plain_byte(*c));
        t += 1;
    }
    t
}

#[cfg(test)]
mod tests {
    use crate::percent::Percent;
    use crate::percent::decode::{count_scalar, decode, decode_scalar, escape_count};
    use core::mem::MaybeUninit;

    /// The configs to test, since a form config also decodes a `+`.
    const CONFIGS: [Percent; 2] = [Percent::UNRESERVED, Percent::FORM];

    /// Gets data with runs of escapes, broken escapes and other chars.
    ///
    /// Every SIMD block kind is decoded with it.
    fn test_data() -> Vec<u8> {
        let mut seed: u32 = 1;
        let mut data: Vec<u8> = Vec::default();
        for run in 0..96 {
            let len: usize = (run * 7) % 40;
            for _ in 0..len {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let random: u8 = (seed >> 16) as u8;
                match run % 4 {
                    0 => data.push(b'a' + random % 26),
                    1 => data.extend(format!("%{random:02X}").as_bytes()),
                    2 => data.extend(format!("%{random:02x}").as_bytes()),
                    _ => data.extend([b'%', b"%0aGg+ "[random as usize % 7], random]),
                }
            }
        }
        data.extend(0..=255);
        data
    }

    /// Decodes the `data` with the `percent` config.
    fn decoded(percent: &Percent, data: &[u8], scalar: bool) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); data.len()];
        let len: usize = if scalar {
            decode_scalar(percent, data, &mut target)
        } else {
            decode(percent, data, &mut target)
        };
        target[..len]
            .iter()
            // SAFETY: Every byte was initialized above.
            .map(|b| unsafe { b.assume_init() })
            .collect()
    }

    #[test]
    fn fn_escape_count() {
        let data: Vec<u8> = test_data();
        for len in 0..=200 {
            for start in [0, 1, 7] {
                let data: &[u8] = &data[start..start + len];
                assert_eq!(escape_count(data), count_scalar(data), "data={data:?}");
            }
        }
        assert_eq!(escape_count(&data), count_scalar(&data));
    }

    #[test]
    fn fn_decode() {
        let data: Vec<u8> = test_data();
        for percent in CONFIGS {
            for len in 0..=200 {
                for start in [0, 1, 7] {
                    let data: &[u8] = &data[start..start + len];
                    let expected: Vec<u8> = decoded(&percent, data, true);
                    assert_eq!(
                        decoded(&percent, data, false),
                        expected,
                        "percent={percent:?} data={data:?}"
                    );
                }
            }
            let expected: Vec<u8> = decoded(&percent, &data, true);
            assert_eq!(
                decoded(&percent, &data, false),
                expected,
                "percent={percent:?}"
            );
        }
    }

    #[test]
    fn fn_decode_exact_target() {
        // The `target` can be exactly the decoded length.
        let data: Vec<u8> = test_data();
        for percent in CONFIGS {
            for len in 0..=200 {
                let data: &[u8] = &data[..len];
                let expected: Vec<u8> = decoded(&percent, data, true);
                let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); expected.len()];
                let len: usize = decode(&percent, data, &mut target);
                assert_eq!(len, expected.len(), "percent={percent:?} data={data:?}");
                // SAFETY: Every byte was initialized above.
                let result: Vec<u8> = target.iter().map(|b| unsafe { b.assume_init() }).collect();
                assert_eq!(result, expected, "percent={percent:?} data={data:?}");
            }
            // Dense escapes test the exact target where fewer than 16 target bytes remain.
            for escapes in 0..=64 {
                let dense: Vec<u8> = b"%41".repeat(escapes);
                let expected: Vec<u8> = vec![b'A'; escapes];
                let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); expected.len()];
                let len: usize = decode(&percent, &dense, &mut target);
                assert_eq!(len, expected.len(), "percent={percent:?} escapes={escapes}");
                // SAFETY: Every byte was initialized above.
                let result: Vec<u8> = target.iter().map(|b| unsafe { b.assume_init() }).collect();
                assert_eq!(result, expected, "percent={percent:?} escapes={escapes}");
            }
        }
    }
}
