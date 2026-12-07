use crate::data::base_58::limbs::Limbs;
use core::mem::MaybeUninit;

/// The base of a group of 5 digits, which is less than `2^30`.
const GROUP_BASE: u64 = 58u64.pow(5);

/// Gets an upper bound of the number of bytes of `len` digits, or `usize::MAX` if it overflows.
///
/// # Note
/// - A digit holds `log256(58) = 0.7322` bytes, so `0.733` bytes per digit is less than 1% more.
#[inline(always)]
pub(crate) const fn max_bytes(len: usize) -> usize {
    match len.checked_mul(733) {
        Some(len) => len.div_ceil(1000),
        None => usize::MAX,
    }
}

/// Decodes the `data` into the `target` with the char `values`.
///
/// Returns the length of the decoded data, or `None` if the `target` is too short.
///
/// # Note
/// - Each leading zero char is decoded as a zero byte, & the other chars are decoded as one big number.
/// - A char that is not in the alphabet is decoded as the `0` digit.
/// - A `target` that is too short can be partly written.
#[inline]
pub(crate) fn decode(
    values: &[u8; 256],
    zero_char: u8,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let zeros: usize = data.iter().take_while(|c| **c == zero_char).count();
    let bytes: &mut [MaybeUninit<u8>] = target.get_mut(zeros..)?;
    let len: usize = decode_number(values, &data[zeros..], bytes)?;
    target[..zeros].fill(MaybeUninit::new(0));
    Some(zeros + len)
}

/// Decodes the digits of the `number` into the `target` with the char `values`, through 32-bit limbs.
///
/// Returns the length of the decoded number, or `None` if the `target` is too short.
#[inline(always)]
fn decode_number(
    values: &[u8; 256],
    number: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let mut limbs: Limbs = Limbs::new(target);
    for (base, value) in groups(values, number) {
        limbs.update(value, 1 << 32, |limb, carry| multiply(limb, base, carry))?;
    }
    let top_len: usize = 4 - limbs.top().leading_zeros() as usize / 8;
    limbs.write(top_len, 4, write_limb)
}

/// Splits the `number` into the values of groups of up to 5 digits, from the most significant, with their bases.
#[inline(always)]
fn groups<'a>(values: &'a [u8; 256], number: &'a [u8]) -> impl Iterator<Item = (u64, u64)> + 'a {
    let (head, body): (&[u8], &[u8]) = number.split_at(number.len() % 5);
    let head: Option<(u64, u64)> =
        (!head.is_empty()).then(|| (58u64.pow(head.len() as u32), group_value(values, head)));
    let body = body.as_chunks::<5>().0.iter();
    head.into_iter()
        .chain(body.map(|group| (GROUP_BASE, group_value(values, group))))
}

/// Gets the value of the digits of the `group`, from the most significant.
#[inline(always)]
fn group_value(values: &[u8; 256], group: &[u8]) -> u64 {
    // The `INVALID` value has none of the bits of the values, so an invalid char is the `0` digit.
    group.iter().fold(0, |value, c| {
        value * 58 + (values[*c as usize] & 0x3F) as u64
    })
}

/// Multiplies the `limb` by the `base` & adds the `carry`, which is less than the `base`.
///
/// Returns the new limb & the carry out of it, which is also less than the `base`.
#[inline(always)]
fn multiply(limb: u32, base: u64, carry: u64) -> (u32, u64) {
    // A limb is less than `2^32` & a base & a carry are less than `2^30`, so this is less than `2^63`.
    let product: u64 = limb as u64 * base + carry;
    (product as u32, product >> 32)
}

/// Writes the last bytes of the `limb` into the `target` in big-endian order, one for each byte of the `target`.
#[inline(always)]
fn write_limb(limb: u32, target: &mut [MaybeUninit<u8>]) {
    for (target, b) in target.iter_mut().rev().zip(limb.to_le_bytes()) {
        target.write(b);
    }
}

#[cfg(test)]
mod tests {
    use crate::base_58::{Alphabet, Base58};
    use crate::data::base_58::decode::{decode, max_bytes};
    use core::mem::MaybeUninit;

    /// Decodes the Bitcoin `data` by multiplying it by 58 one digit at a time, with invalid chars as the `0` digit.
    fn reference(data: &[u8]) -> Vec<u8> {
        let chars: &[u8; 58] = Alphabet::Bitcoin.chars();
        let zeros: usize = data.iter().take_while(|c| **c == chars[0]).count();
        let mut bytes: Vec<u8> = Vec::default();
        for c in &data[zeros..] {
            let mut carry: u32 = chars.iter().position(|a| a == c).unwrap_or(0) as u32;
            for b in &mut bytes {
                let value: u32 = *b as u32 * 58 + carry;
                *b = value as u8;
                carry = value >> 8;
            }
            while carry > 0 {
                bytes.push(carry as u8);
                carry >>= 8;
            }
        }
        bytes.extend(core::iter::repeat_n(0, zeros));
        bytes.reverse();
        bytes
    }

    /// Gets the lengths of the test data, which are shorter under Miri since it's slow.
    fn test_lens() -> Vec<usize> {
        if cfg!(miri) {
            (0..=32).collect()
        } else {
            (0..=400).chain([1400]).collect()
        }
    }

    /// Gets pseudo-random chars of the `len`, with the `zeros` leading zero chars, & invalid chars if `invalid`.
    fn test_data(len: usize, zeros: usize, invalid: bool) -> Vec<u8> {
        let chars: &[u8; 58] = Alphabet::Bitcoin.chars();
        let mut seed: u64 = len as u64 + 1;
        (0..len)
            .map(|i| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let random: usize = (seed >> 33) as usize;
                match (i < zeros, invalid) {
                    (true, _) => chars[0],
                    (false, true) => random as u8,
                    (false, false) => chars[random % 58],
                }
            })
            .collect()
    }

    /// Decodes the Bitcoin `data` into a target of the `target_len`.
    fn decoded(data: &[u8], target_len: usize) -> Option<Vec<u8>> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); target_len];
        let len: usize = decode(Alphabet::Bitcoin.values(), b'1', data, &mut target)?;
        Some(
            target[..len]
                .iter()
                .map(|b| unsafe { b.assume_init() })
                .collect(),
        )
    }

    #[test]
    fn fn_max_bytes() {
        // A digit holds `log256(58)` bytes, so `n` digits hold at most `ceil(n * log256(58))` bytes.
        for len in 0..=10_000 {
            let bytes: usize = (len as f64 * 58f64.log(256.0)).ceil() as usize;
            assert!(max_bytes(len) >= bytes, "len={len}");
        }
        assert_eq!(max_bytes(usize::MAX), usize::MAX);
    }

    #[test]
    fn fn_decode() {
        for len in test_lens() {
            for (zeros, invalid) in [(0, false), (1, false), (2, false), (len, false), (0, true)] {
                let data: Vec<u8> = test_data(len, zeros.min(len), invalid);
                let expected: Vec<u8> = reference(&data);
                let max_len: usize = Base58::BITCOIN.decoded_len(&data);
                assert_eq!(
                    decoded(&data, max_len),
                    Some(expected.clone()),
                    "data={data:?}"
                );
                assert_eq!(
                    decoded(&data, expected.len()),
                    Some(expected.clone()),
                    "data={data:?}"
                );
                if let Some(short_len) = expected.len().checked_sub(1) {
                    assert_eq!(decoded(&data, short_len), None, "data={data:?}");
                }
            }
        }
    }
}
