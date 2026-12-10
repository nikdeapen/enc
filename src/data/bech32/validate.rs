use crate::Error;
use crate::bech32::Variant;
use crate::data::bech32::checksum::{hrp_checksum, step, step_pair};
use crate::data::bech32::decode::{INVALID, VALUES};
use crate::data::bech32::encode::{CHECKSUM_LEN, SEPARATOR};
use crate::data::util::{invalid_char, invalid_data};

/// Checks if the `data` is valid for the `hrp` & the `variant`, which match in either case.
///
/// # Note
/// - The data has the `hrp` in either case, the separator, the chars & the checksum, with no mixed case.
/// - The chars before the checksum are bytes: their count is not 1, 3 or 6 more than a multiple of 8, & the unused bits are 0.
#[inline]
pub(crate) fn is_valid(hrp: &[u8], variant: Variant, data: &[u8]) -> bool {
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
        && !is_mixed_case(data)
        && is_checksum_valid(hrp, variant, chars)
        && has_unset_unused_bits(&chars[..len])
}

/// Checks if `len` data chars hold whole bytes, which they don't when it's 1, 3 or 6 more than a multiple of 8.
#[inline(always)]
pub(crate) const fn is_data_len(len: usize) -> bool {
    !matches!(len % 8, 1 | 3 | 6)
}

/// Checks if the `data` has both uppercase & lowercase letters.
#[inline(always)]
fn is_mixed_case(data: &[u8]) -> bool {
    let (upper, lower): (bool, bool) = data.iter().fold((false, false), |(upper, lower), c| {
        (
            upper | c.is_ascii_uppercase(),
            lower | c.is_ascii_lowercase(),
        )
    });
    upper & lower
}

/// Checks if the `chars` are chars with a checksum that leaves the constant of the `variant`, after the `hrp`.
#[inline(always)]
fn is_checksum_valid(hrp: &[u8], variant: Variant, chars: &[u8]) -> bool {
    let mut checksum: u32 = hrp_checksum(hrp);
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

/// Checks if the unused bits of the last of the valid data `chars` are 0.
#[inline(always)]
fn has_unset_unused_bits(chars: &[u8]) -> bool {
    let unused_bits: usize = chars.len() * 5 % 8;
    chars
        .last()
        .is_none_or(|c| VALUES[*c as usize] & ((1 << unused_bits) - 1) == 0)
}

/// Creates the error for the `data` that does not start with the `hrp` & the separator.
#[cold]
#[inline(never)]
pub(crate) fn hrp_error(hrp: &[u8], data: &[u8]) -> Error {
    match data.iter().rposition(|c| *c == SEPARATOR) {
        Some(end) => invalid_data(format_args!(
            "the human-readable part \"{}\" is not \"{}\"",
            data[..end].escape_ascii(),
            hrp.escape_ascii()
        )),
        None => invalid_data(format_args!("missing the separator '1'")),
    }
}

/// Creates the error for the invalid `data` that starts with the `hrp` & the separator & has room for the checksum.
///
/// The error is for the first invalid char, the number of data chars, mixed case, the checksum, or else the unused bits.
#[cold]
#[inline(never)]
pub(crate) fn invalid_chars_error(hrp: &[u8], variant: Variant, data: &[u8]) -> Error {
    let start: usize = hrp.len() + 1;
    let chars: &[u8] = data.get(start..).unwrap_or_default();
    let len: usize = chars.len().saturating_sub(CHECKSUM_LEN);
    if let Some(i) = chars
        .iter()
        .position(|c| VALUES[*c as usize] & INVALID != 0)
    {
        invalid_char(data, start + i)
    } else if !is_data_len(len) {
        data_len_error(len)
    } else if is_mixed_case(data) {
        mixed_case_error(data)
    } else if !is_checksum_valid(hrp, variant, chars) {
        checksum_error(hrp, variant, chars)
    } else {
        let index: usize = (start + len).saturating_sub(1);
        invalid_data(format_args!(
            "the unused bits of the char at index {index} are set"
        ))
    }
}

/// Creates the error for the `len` data chars, which don't hold whole bytes.
#[cold]
#[inline(never)]
pub(crate) fn data_len_error(len: usize) -> Error {
    invalid_data(format_args!("invalid number of data chars: {len}"))
}

/// Creates the error for the `data` with mixed case, at the first letter in the other case than the first letter.
fn mixed_case_error(data: &[u8]) -> Error {
    let upper: Option<usize> = data.iter().position(u8::is_ascii_uppercase);
    let lower: Option<usize> = data.iter().position(u8::is_ascii_lowercase);
    let index: usize = upper.max(lower).unwrap_or_default();
    invalid_data(format_args!("mixed case at index {index}"))
}

/// Creates the error for the valid `chars` with a checksum that is invalid for the `hrp` & the `variant`.
fn checksum_error(hrp: &[u8], variant: Variant, chars: &[u8]) -> Error {
    let (other, reason): (Variant, &str) = match variant {
        Variant::Bech32 => (Variant::Bech32m, "the checksum is for bech32m, not bech32"),
        Variant::Bech32m => (Variant::Bech32, "the checksum is for bech32, not bech32m"),
    };
    if is_checksum_valid(hrp, other, chars) {
        invalid_data(format_args!("{reason}"))
    } else {
        invalid_data(format_args!("invalid checksum"))
    }
}
