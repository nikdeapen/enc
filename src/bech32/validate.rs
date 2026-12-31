use crate::bech32::Variant;
use crate::bech32::checksum::{step, step_pair};
use crate::bech32::decode::{INVALID, VALUES, decoded_len};
use crate::bech32::encode::{CHECKSUM_LEN, SEPARATOR, segwit_variant};
use crate::util::{invalid_at, invalid_char, invalid_len, invalid_with};
use crate::{Case, Error};
use core::fmt::Arguments;

/// The most chars of a segwit address.
const SEGWIT_MAX_LEN: usize = 90;

/// The highest segwit version.
const SEGWIT_MAX_VERSION: u8 = 16;

/// Checks if the data is valid.
///
/// # Note
/// - The `hrp_checksum` is the precomputed checksum of the `hrp`.
/// - When `case` is `Some`, every letter must be in that case.
/// - When `case` is `None`, either case is accepted. Mixed case is not.
/// - The chars between the separator and the checksum hold whole bytes. Their unused bits are 0.
#[inline]
pub(super) fn is_valid(
    hrp: &[u8],
    hrp_checksum: u32,
    variant: Variant,
    case: Option<Case>,
    data: &[u8],
) -> bool {
    let Some((data_hrp, [SEPARATOR, chars @ ..])): Option<(&[u8], &[u8])> =
        data.split_at_checked(hrp.len())
    else {
        return false;
    };
    let Some(len): Option<usize> = chars.len().checked_sub(CHECKSUM_LEN) else {
        return false;
    };
    data_hrp.eq_ignore_ascii_case(hrp)
        && is_data_len(len)
        && is_unused_bits_unset(&chars[..len])
        && is_valid_case(data, case)
        && is_checksum_valid(hrp_checksum, variant, chars)
}

/// Checks if the data is valid 5-bit values.
///
/// # Note
/// - The `hrp_checksum` is the precomputed checksum of the `hrp`.
/// - When `case` is `Some`, every letter must be in that case.
/// - When `case` is `None`, either case is accepted. Mixed case is not.
#[inline]
pub(super) fn is_valid_values(
    hrp: &[u8],
    hrp_checksum: u32,
    variant: Variant,
    case: Option<Case>,
    data: &[u8],
) -> bool {
    let Some((data_hrp, [SEPARATOR, chars @ ..])): Option<(&[u8], &[u8])> =
        data.split_at_checked(hrp.len())
    else {
        return false;
    };
    chars.len() >= CHECKSUM_LEN
        && data_hrp.eq_ignore_ascii_case(hrp)
        && is_valid_case(data, case)
        && is_checksum_valid(hrp_checksum, variant, chars)
}

/// Checks if the data is a valid segwit address.
///
/// # Note
/// - The `hrp_checksum` is the precomputed checksum of the `hrp`.
/// - When `case` is `Some`, every letter must be in that case.
/// - When `case` is `None`, either case is accepted. Mixed case is not.
/// - The version is at most `SEGWIT_MAX_VERSION`.
/// - The checksum is bech32 for version 0 and bech32m for the other versions.
/// - The program is 2 to 40 bytes. It is 20 or 32 bytes for version 0.
/// - The unused bits of the program are 0.
#[inline]
pub(super) fn is_valid_segwit(
    hrp: &[u8],
    hrp_checksum: u32,
    case: Option<Case>,
    data: &[u8],
) -> bool {
    let Some((data_hrp, [SEPARATOR, chars @ ..])): Option<(&[u8], &[u8])> =
        data.split_at_checked(hrp.len())
    else {
        return false;
    };
    let Some(len): Option<usize> = chars.len().checked_sub(1 + CHECKSUM_LEN) else {
        return false;
    };
    let version: u8 = VALUES[chars[0] as usize];
    data.len() <= SEGWIT_MAX_LEN
        && data_hrp.eq_ignore_ascii_case(hrp)
        && is_program_len(version, len)
        && is_unused_bits_unset(&chars[1..1 + len])
        && is_valid_case(data, case)
        && is_checksum_valid(hrp_checksum, segwit_variant(version), chars)
}

/// Checks if a version with `len` program chars is valid.
///
/// # Note
/// - The version is at most `SEGWIT_MAX_VERSION`.
/// - The chars hold 2 to 40 whole bytes. They hold 20 or 32 bytes for version 0.
#[inline(always)]
const fn is_program_len(version: u8, len: usize) -> bool {
    let bytes: usize = decoded_len(len);
    version <= SEGWIT_MAX_VERSION
        && is_data_len(len)
        && match version {
            0 => bytes == 20 || bytes == 32,
            _ => 2 <= bytes && bytes <= 40,
        }
}

/// Checks if `len` data chars hold whole bytes.
///
/// # Note
/// - They don't when `len` is 1, 3 or 6 more than a multiple of 8.
#[inline(always)]
pub(super) const fn is_data_len(len: usize) -> bool {
    !matches!(len % 8, 1 | 3 | 6)
}

/// Checks if the case of the data is valid.
///
/// # Note
/// - When `case` is `Some`, every letter must be in that case.
/// - When `case` is `None`, either case is accepted. Mixed case is not.
#[inline(always)]
fn is_valid_case(data: &[u8], case: Option<Case>) -> bool {
    match case {
        Some(Case::Upper) => !data.iter().any(u8::is_ascii_lowercase),
        Some(Case::Lower) => !data.iter().any(u8::is_ascii_uppercase),
        None => !is_mixed_case(data),
    }
}

/// Checks if the data has both uppercase and lowercase letters.
#[inline(always)]
fn is_mixed_case(data: &[u8]) -> bool {
    let (upper, lower): (bool, bool) =
        data.iter()
            .fold((false, false), |(upper, lower): (bool, bool), c: &u8| {
                (
                    upper | c.is_ascii_uppercase(),
                    lower | c.is_ascii_lowercase(),
                )
            });
    upper & lower
}

/// Checks if the chars and their checksum are valid.
///
/// # Note
/// - The checksum starts from the `hrp_checksum`. It must leave the constant of the `variant`.
#[inline(always)]
fn is_checksum_valid(hrp_checksum: u32, variant: Variant, chars: &[u8]) -> bool {
    let mut checksum: u32 = hrp_checksum;
    let mut invalid: u8 = 0;
    let (pairs, rest): (&[[u8; 2]], &[u8]) = chars.as_chunks::<2>();
    for [first, second] in pairs {
        let (first, second): (u8, u8) = (VALUES[*first as usize], VALUES[*second as usize]);
        invalid |= first | second;
        checksum = step_pair(checksum, first & 31, second & 31);
    }
    for c in rest {
        let value: u8 = VALUES[*c as usize];
        invalid |= value;
        checksum = step(checksum, value & 31);
    }
    invalid & INVALID == 0 && checksum == variant.constant()
}

/// Checks if the unused bits of the last data char are 0.
///
/// # Note
/// - The chars are not validated. So an invalid last char passes.
#[inline(always)]
fn is_unused_bits_unset(chars: &[u8]) -> bool {
    let unused_bits: usize = (chars.len() % 8) * 5 % 8;
    chars
        .last()
        .is_none_or(|c: &u8| VALUES[*c as usize] & ((1 << unused_bits) - 1) == 0)
}

/// Creates the error for data that has the wrong prefix or is too short.
///
/// # Note
/// - The prefix ends with the last separator. It must be the `hrp` and the separator.
/// - It's `None` if the data has the right prefix and isn't shorter than the `min`.
#[cold]
#[inline(never)]
pub(super) fn prefix_error(hrp: &[u8], min: usize, data: &[u8]) -> Option<Error> {
    let Some(separator): Option<usize> = data.iter().rposition(|c: &u8| *c == SEPARATOR) else {
        return Some(hrp_error(hrp, data));
    };
    if separator != hrp.len() || !data[..separator].eq_ignore_ascii_case(hrp) {
        return Some(hrp_error(hrp, data));
    }
    (data.len() < min).then(|| short_error(min, data.len()))
}

/// Creates the error for data that is too short.
///
/// # Note
/// - The `min` has room for the human-readable part, the separator and the checksum. It also has
///   room for the version of a segwit address.
/// - The `min` is first. So the caller can keep the `len` where the call takes it.
#[cold]
#[inline(never)]
pub(super) fn short_error(min: usize, len: usize) -> Error {
    invalid_len("chars", len, format_args!("must be at least {min}"))
}

/// Creates the error for data that has the wrong prefix.
///
/// # Note
/// - It names the human-readable part before the last separator. Or else it names the missing
///   separator.
#[cold]
#[inline(never)]
fn hrp_error(hrp: &[u8], data: &[u8]) -> Error {
    match data.iter().rposition(|c: &u8| *c == SEPARATOR) {
        // A human-readable part has at most 83 chars. So a longer one is only shown by its length.
        Some(end) if end > 83 => long_hrp_error(hrp, end),
        Some(end) => wrong_hrp_error(hrp, &data[..end]),
        None => invalid_at(None, "missing the separator '1'"),
    }
}

/// Creates the error for a human-readable part that is too long to show.
///
/// # Note
/// - It shows the `len` of the part instead.
fn long_hrp_error(hrp: &[u8], len: usize) -> Error {
    invalid_with(
        None,
        "wrong human-readable part",
        format_args!(
            "the human-readable part of {len} chars is not \"{}\"",
            hrp.escape_ascii()
        ),
    )
}

/// Creates the error for a wrong human-readable part.
fn wrong_hrp_error(hrp: &[u8], data_hrp: &[u8]) -> Error {
    invalid_with(
        None,
        "wrong human-readable part",
        format_args!(
            "the human-readable part \"{}\" is not \"{}\"",
            data_hrp.escape_ascii(),
            hrp.escape_ascii()
        ),
    )
}

/// Creates the error for invalid data.
///
/// # Note
/// - It names the first problem. The order is the chars, the number of data chars, the checksum and
///   the unused bits.
/// - The problem with the chars is the first invalid char or letter in the other case.
/// - The `data` must start with the `hrp` and the separator.
/// - The `data` must have room for the checksum.
#[cold]
#[inline(never)]
pub(super) fn invalid_chars_error(
    hrp: &[u8],
    hrp_checksum: u32,
    variant: Variant,
    data: &[u8],
) -> Error {
    let start: usize = hrp.len() + 1;
    let chars: &[u8] = data.get(start..).unwrap_or_default();
    let len: usize = chars.len().saturating_sub(CHECKSUM_LEN);
    if let Some(error) = first_char_error(data, start) {
        error
    } else if !is_data_len(len) {
        data_len_error(len)
    } else if !is_checksum_valid(hrp_checksum, variant, chars) {
        checksum_error(hrp_checksum, variant, chars)
    } else {
        unused_bits_error((start + len).saturating_sub(1))
    }
}

/// Creates the error for invalid segwit data.
///
/// # Note
/// - It names the first problem. The order is the length, the chars, the version, the checksum, the
///   number of program chars, the unused bits and the program length.
/// - The problem with the chars is the first invalid char or letter in the other case.
/// - The `data` must start with the `hrp` and the separator.
/// - The `data` must have room for the version and the checksum.
#[cold]
#[inline(never)]
pub(super) fn invalid_segwit_error(hrp: &[u8], hrp_checksum: u32, data: &[u8]) -> Error {
    let start: usize = hrp.len() + 1;
    let chars: &[u8] = data.get(start..).unwrap_or_default();
    if data.len() > SEGWIT_MAX_LEN {
        segwit_len_error(data.len())
    } else if let Some(error) = first_char_error(data, start) {
        error
    } else {
        version_program_error(hrp_checksum, start, chars)
    }
}

/// Creates the error for segwit data that is too long.
fn segwit_len_error(len: usize) -> Error {
    invalid_len(
        "chars",
        len,
        format_args!("must be at most {SEGWIT_MAX_LEN}"),
    )
}

/// Creates the error for invalid segwit chars after the separator.
///
/// # Note
/// - It names the first problem. The order is the version, the checksum, the number of program
///   chars, the unused bits and the program length.
/// - The `chars` start at the `start` of the data.
/// - The `chars` must all be valid.
/// - The `chars` must have room for the version and the checksum.
fn version_program_error(hrp_checksum: u32, start: usize, chars: &[u8]) -> Error {
    let len: usize = chars.len().saturating_sub(1 + CHECKSUM_LEN);
    let version: u8 = chars.first().map_or(INVALID, |c: &u8| VALUES[*c as usize]);
    let variant: Variant = segwit_variant(version);
    if version > SEGWIT_MAX_VERSION {
        version_error(start, version)
    } else if !is_checksum_valid(hrp_checksum, variant, chars) {
        checksum_error(hrp_checksum, variant, chars)
    } else if !is_data_len(len) {
        data_len_error(len)
    } else if !is_unused_bits_unset(&chars[1..1 + len]) {
        unused_bits_error(start + len)
    } else {
        program_len_error(version, decoded_len(len))
    }
}

/// Creates the error for a segwit version that is too big.
fn version_error(index: usize, version: u8) -> Error {
    invalid_with(
        Some(index),
        "the witness version is too big",
        format_args!(
            "the witness version {version} is too big (must be at most {SEGWIT_MAX_VERSION})"
        ),
    )
}

/// Creates the error for a segwit program whose length is wrong for its version.
fn program_len_error(version: u8, len: usize) -> Error {
    let rule: &str = match version {
        0 => "must be 20 or 32 for version 0",
        _ => "must be 2 to 40",
    };
    invalid_with(
        None,
        "invalid program length",
        format_args!("invalid program length: {len} bytes ({rule})"),
    )
}

/// Creates the error for the last data char when its unused bits are set.
fn unused_bits_error(index: usize) -> Error {
    invalid_at(Some(index), "the unused bits of the char are set")
}

/// Creates the error for invalid data of 5-bit values.
///
/// # Note
/// - It names the first invalid char or letter in the other case. Or else it names the checksum.
/// - The `data` must start with the `hrp` and the separator.
/// - The `data` must have room for the checksum.
#[cold]
#[inline(never)]
pub(super) fn invalid_values_error(
    hrp: &[u8],
    hrp_checksum: u32,
    variant: Variant,
    data: &[u8],
) -> Error {
    let start: usize = hrp.len() + 1;
    let chars: &[u8] = data.get(start..).unwrap_or_default();
    first_char_error(data, start).unwrap_or_else(|| checksum_error(hrp_checksum, variant, chars))
}

/// Creates the error for `len` data chars that don't hold whole bytes.
#[cold]
#[inline(never)]
pub(super) fn data_len_error(len: usize) -> Error {
    let rule: Arguments = format_args!("can't be 1, 3 or 6 more than a multiple of 8");
    invalid_len("data chars", len, rule)
}

/// Creates the error for the first bad char of the data.
///
/// # Note
/// - An invalid char from the `start` is bad.
/// - A letter in the other case than the first letter is bad.
/// - It's `None` if no char is bad.
fn first_char_error(data: &[u8], start: usize) -> Option<Error> {
    let invalid: Option<usize> = data[start..]
        .iter()
        .position(|c: &u8| VALUES[*c as usize] & INVALID != 0)
        .map(|i: usize| start + i);
    let upper: Option<usize> = data.iter().position(u8::is_ascii_uppercase);
    let lower: Option<usize> = data.iter().position(u8::is_ascii_lowercase);
    let mixed: Option<usize> = upper
        .zip(lower)
        .map(|(upper, lower): (usize, usize)| upper.max(lower));
    match (invalid, mixed) {
        (Some(invalid), Some(mixed)) if mixed < invalid => Some(mixed_case_error(mixed)),
        (Some(invalid), _) => Some(invalid_char(data, invalid)),
        (None, mixed) => mixed.map(mixed_case_error),
    }
}

/// Creates the error for a letter in the other case than the first letter.
fn mixed_case_error(index: usize) -> Error {
    invalid_at(Some(index), "mixed case")
}

/// Creates the error for valid chars with an invalid checksum.
///
/// # Note
/// - The checksum is invalid for the `hrp_checksum` and the `variant`.
fn checksum_error(hrp_checksum: u32, variant: Variant, chars: &[u8]) -> Error {
    let (other, reason): (Variant, &str) = match variant {
        Variant::Bech32 => (Variant::Bech32m, "the checksum is for bech32m, not bech32"),
        Variant::Bech32m => (Variant::Bech32, "the checksum is for bech32, not bech32m"),
    };
    if is_checksum_valid(hrp_checksum, other, chars) {
        invalid_at(None, reason)
    } else {
        invalid_at(None, "invalid checksum")
    }
}

#[cfg(test)]
#[cfg(feature = "alloc")]
mod tests {
    use super::*;
    use crate::bech32::{Bech32Values, Segwit};

    /// Checks if a segwit program is valid by the rules of BIP-173 and BIP-350.
    ///
    /// # Note
    /// - The program has `len` chars. The last one has the value `last`.
    fn is_program(version: u8, len: usize, last: u8) -> bool {
        let is_bytes_len: bool = match (version, len * 5 / 8) {
            (0, bytes) => bytes == 20 || bytes == 32,
            (1..=16, bytes) => (2..=40).contains(&bytes),
            _ => false,
        };
        let unused_bits: usize = len * 5 % 8;
        is_bytes_len && unused_bits <= 4 && last.trailing_zeros() as usize >= unused_bits
    }

    /// Checks that a config only accepts valid programs of a version.
    fn check_programs(segwit: &Segwit, version: u8) {
        let variant: Variant = match version {
            0 => Variant::Bech32,
            _ => Variant::Bech32m,
        };
        let coder: Bech32Values =
            Bech32Values::new(segwit.hrp(), variant, Case::Lower).expect("the prefix is valid");
        for len in 1..=72 {
            for last in [0, 1, 2, 4, 8, 16] {
                let mut values: Vec<u8> = vec![0; 1 + len];
                (values[0], values[len]) = (version, last);
                // The checksum is valid. So only the other rules can reject the address.
                let address: String = coder.encode_as_string(&values);
                let expected: bool = is_program(version, len, last) && address.len() <= 90;
                assert_eq!(segwit.is_valid(&address), expected, "address={address}");
            }
        }
    }

    #[test]
    fn checks_each_rule_of_a_segwit_address() {
        // The longest programs don't fit after the long prefix.
        for hrp in ["bc", "a-much-longer-prefix"] {
            let segwit: Segwit = Segwit::new(hrp, Case::Lower).expect("the prefix is valid");
            for version in 0..32 {
                check_programs(&segwit, version);
            }
        }
    }
}
