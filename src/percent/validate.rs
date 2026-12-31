use crate::Error;
use crate::hex::Hex;
use crate::percent::Percent;
use crate::percent::decode::is_escape_start;
use crate::percent::simd::{canonical_blocks, valid_blocks};
use crate::util::{CharName, invalid_at, invalid_char, invalid_with, other_case};

/// Checks if the data is valid.
///
/// # Note
/// - The hex chars of an escape are letters and digits. So each char can be checked on its own.
#[inline]
pub(super) fn is_valid(percent: &Percent, data: &[u8]) -> bool {
    valid_blocks(percent, data).is_some_and(|checked: usize| {
        (checked..data.len()).all(|i: usize| is_valid_start(percent, &data[i..]))
    })
}

/// Checks if the data is canonical.
#[inline]
pub(super) fn is_canonical(percent: &Percent, data: &[u8]) -> bool {
    canonical_blocks(percent, data).is_some_and(|checked: usize| {
        (checked..data.len()).all(|i: usize| is_canonical_start(percent, &data[i..]))
    })
}

/// Checks if the first char of the data is valid.
///
/// # Note
/// - It must be a char that is valid as itself or the `%` of an escape.
#[inline(always)]
fn is_valid_start(percent: &Percent, data: &[u8]) -> bool {
    match *data {
        [b'%', ..] => is_escape_start(data),
        [c, ..] => percent.is_valid_plain(c),
        [] => true,
    }
}

/// Checks if the first char of the data is canonical.
///
/// # Note
/// - It must be valid.
/// - A `%` must start an escape of a byte that the config escapes. The hex must be in the case of
///   the config.
#[inline(always)]
fn is_canonical_start(percent: &Percent, data: &[u8]) -> bool {
    match *data {
        [b'%', a, b, ..] => {
            let hex: Hex = percent.hex();
            hex.is_canonical_char(a)
                & hex.is_canonical_char(b)
                & percent.is_escaped(hex.decode_byte([a, b]))
        }
        [c, ..] => percent.is_valid_plain(c),
        [] => true,
    }
}

/// Creates the error for invalid data.
///
/// # Note
/// - It names the first invalid char. That can be a `%` without 2 hex chars after it.
#[cold]
#[inline(never)]
pub(super) fn invalid_error(percent: &Percent, data: &[u8]) -> Error {
    let index: Option<usize> =
        (0..data.len()).find(|i: &usize| !is_valid_start(percent, &data[*i..]));
    debug_assert!(index.is_some(), "valid data has no error");
    match index {
        Some(i) if data[i] == b'%' => invalid_at(Some(i), "the '%' is not followed by 2 hex chars"),
        Some(i) => invalid_char(data, i),
        None => Error::invalid_encoded_data(),
    }
}

/// Creates the error for data that isn't canonical.
///
/// # Note
/// - It has the reason the data is invalid. Or else it names the first escape that isn't canonical.
#[cold]
#[inline(never)]
pub(super) fn non_canonical_error(percent: &Percent, data: &[u8]) -> Error {
    if !is_valid(percent, data) {
        return invalid_error(percent, data);
    }
    let index: Option<usize> =
        (0..data.len()).find(|i: &usize| !is_canonical_start(percent, &data[*i..]));
    debug_assert!(index.is_some(), "canonical data has no error");
    match index {
        Some(i) => non_canonical_escape_error(percent, data, i),
        None => Error::invalid_encoded_data(),
    }
}

/// Creates the error for an escape that isn't canonical.
///
/// # Note
/// - It names the first hex char in the other case. Or else it names a byte that the encoding does
///   not escape.
/// - The escape at the `index` must be valid.
fn non_canonical_escape_error(percent: &Percent, data: &[u8], index: usize) -> Error {
    let hex: Hex = percent.hex();
    let pair: [u8; 2] = [data[index + 1], data[index + 2]];
    match pair.iter().position(|c: &u8| !hex.is_canonical_char(*c)) {
        Some(i) => other_case(data, index + 1 + i),
        None => {
            let c: u8 = hex.decode_byte(pair);
            let message: &str =
                "not canonical: the escape is of a byte the encoding does not escape";
            invalid_with(
                Some(index),
                message,
                format_args!(
                    "not canonical: the escape is of {}, which the encoding does not escape",
                    CharName { c }
                ),
            )
        }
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
    /// - They are built with and without a space, a `+` and a `/`.
    const CONFIGS: [Percent; 5] = [
        Percent::UNRESERVED,
        Percent::new(SpecialSet::EMPTY, Case::Lower),
        Percent::new(SpecialSet::from_chars(b" +/"), Case::Upper),
        Percent::FORM,
        Percent::new_form(SpecialSet::from_chars(b" +/"), Case::Lower),
    ];

    /// Gets valid data with escapes in both cases, of bytes that do and don't need encoding.
    fn test_data() -> Vec<u8> {
        let mut seed: u32 = 1;
        let mut data: Vec<u8> = Vec::default();
        for _ in 0..400 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let random: u8 = (seed >> 16) as u8;
            match random % 4 {
                0 => data.extend(format!("%{random:02X}").as_bytes()),
                1 => data.extend(format!("%{random:02x}").as_bytes()),
                2 => data.extend(format!("%{:02X}", b'a' + random % 26).as_bytes()),
                _ => data.push(b'a' + random % 26),
            }
        }
        data
    }

    /// Checks that the data checks the same with SIMD as one char at a time.
    fn assert_checks_like_scalar(percent: &Percent, data: &[u8]) {
        let len: usize = data.len();
        let valid: bool = (0..len).all(|j: usize| is_valid_start(percent, &data[j..]));
        let canonical: bool = (0..len).all(|j: usize| is_canonical_start(percent, &data[j..]));
        assert_eq!(
            is_valid(percent, data),
            valid,
            "percent={percent:?} data={data:?}"
        );
        assert_eq!(
            is_canonical(percent, data),
            canonical,
            "percent={percent:?} data={data:?}"
        );
    }

    #[test]
    fn checks_with_simd_like_one_char_at_a_time() {
        let data: Vec<u8> = test_data();
        for percent in CONFIGS {
            // Every length and a few bytes at a few positions.
            // So the SIMD blocks match the scalar checks.
            for len in 0usize..=200 {
                for i in [0, len / 2, len.saturating_sub(1)]
                    .into_iter()
                    .filter(|i: &usize| *i < len)
                {
                    for b in [b'%', b' ', b'+', b'a', b'G', b'0', b'f', b'F', 0x80] {
                        let mut data: Vec<u8> = data[..len].to_vec();
                        data[i] = b;
                        assert_checks_like_scalar(&percent, &data);
                    }
                }
            }
        }
    }

    #[test]
    fn checks_every_char_of_an_escape() {
        for percent in CONFIGS {
            let [high, low]: [u8; 2] = percent.hex().encode_byte(0xFF);
            for len in [20, 70] {
                // The other chars are canonical. So the replaced one decides the result.
                let mut data: Vec<u8> = vec![b'z'; len];
                for i in [1, 2] {
                    for c in 0..=u8::MAX {
                        data[..3].copy_from_slice(&[b'%', high, low]);
                        data[i] = c;
                        assert_checks_like_scalar(&percent, &data);
                    }
                }
            }
        }
    }
}
