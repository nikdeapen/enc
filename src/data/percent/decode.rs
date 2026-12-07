use crate::data::percent::simd::{count_escape_blocks, decode_blocks};
use crate::hex::Hex;
use core::mem::MaybeUninit;

/// Checks if the `data` starts with an escape: a `%` with 2 hex chars after it, in either case.
#[inline(always)]
pub(crate) const fn starts_with_escape(data: &[u8]) -> bool {
    matches!(*data, [b'%', a, b, ..] if Hex::UPPER.is_char(a) & Hex::UPPER.is_char(b))
}

/// Counts the escapes in the `data`.
///
/// # Note
/// - The hex chars of an escape can't be a `%`, so escapes never overlap & each one can be found on its own.
#[inline]
pub(crate) fn escape_count(data: &[u8]) -> usize {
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

/// Decodes the `data` into the `target`.
///
/// Returns the length of the decoded data.
///
/// # Note
/// - The `target` must hold at least the decoded length.
/// - The decoded bytes are written to the start of the `target`, so it can start uninitialized.
#[inline]
pub(crate) fn decode(data: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let (decoded, written): (usize, usize) = decode_blocks(data, target);
    written + decode_scalar(&data[decoded..], &mut target[written..])
}

/// Decodes the `rest` of the data into the `target` one byte at a time.
///
/// Returns the length of the decoded data.
#[inline(always)]
fn decode_scalar(rest: &[u8], target: &mut [MaybeUninit<u8>]) -> usize {
    let mut rest: &[u8] = rest;
    let mut t: usize = 0;
    while let (Some(&[c, a, b]), Some(out)) = (rest.first_chunk::<3>(), target.get_mut(t)) {
        let escape: bool = (c == b'%') & Hex::UPPER.is_char(a) & Hex::UPPER.is_char(b);
        out.write(if escape {
            Hex::UPPER.decode_byte([a, b])
        } else {
            c
        });
        t += 1;
        rest = &rest[1 + 2 * escape as usize..];
    }

    // Fewer than 3 bytes can't hold an escape, so they decode as themselves.
    for (target, c) in target[t..].iter_mut().zip(rest) {
        target.write(*c);
    }
    t + rest.len()
}

#[cfg(test)]
mod tests {
    use crate::data::percent::decode::{count_scalar, decode, decode_scalar, escape_count};
    use core::mem::MaybeUninit;

    /// Gets data with runs of escapes, broken escapes & other chars, so every SIMD block kind is decoded.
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
                    _ => data.extend([b'%', b"%0aGg"[random as usize % 5], random]),
                }
            }
        }
        data.extend(0..=255);
        data
    }

    /// Decodes the `data`.
    fn decoded(data: &[u8], scalar: bool) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); data.len()];
        let len: usize = if scalar {
            decode_scalar(data, &mut target)
        } else {
            decode(data, &mut target)
        };
        target[..len]
            .iter()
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
        for len in 0..=200 {
            for start in [0, 1, 7] {
                let data: &[u8] = &data[start..start + len];
                assert_eq!(decoded(data, false), decoded(data, true), "data={data:?}");
            }
        }
        assert_eq!(decoded(&data, false), decoded(&data, true));
    }

    #[test]
    fn fn_decode_exact_target() {
        // The `target` can be exactly the decoded length.
        let data: Vec<u8> = test_data();
        for len in 0..=200 {
            let data: &[u8] = &data[..len];
            let expected: Vec<u8> = decoded(data, true);
            let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); expected.len()];
            assert_eq!(decode(data, &mut target), expected.len(), "data={data:?}");
            let result: Vec<u8> = target.iter().map(|b| unsafe { b.assume_init() }).collect();
            assert_eq!(result, expected, "data={data:?}");
        }
    }
}
