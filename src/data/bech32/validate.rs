use crate::bech32::Variant;
use crate::data::bech32::checksum::{hrp_checksum, step, step_pair};
use crate::data::bech32::decode::{INVALID, VALUES};
use crate::data::bech32::encode::{CHECKSUM_LEN, SEPARATOR};

/// Checks if the `data` is valid for the lowercase `hrp` & the `variant`.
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
        && !matches!(len % 8, 1 | 3 | 6)
        && !is_mixed_case(data)
        && is_checksum_valid(hrp, variant, chars)
        && has_unset_unused_bits(&chars[..len])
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

/// Checks if the `chars` are chars with a checksum that leaves the constant of the `variant`, after the lowercase `hrp`.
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
