use crate::util::radix::{Limbs, limb_base};
use core::mem::MaybeUninit;

/// The value of a char that is not a digit.
///
/// # Note
/// - It has the top bit. No value of a digit has it.
/// - It has none of the bits of those values. It decodes as `0`.
pub(crate) const INVALID_DIGIT: u8 = 0x80;

/// Creates the values of the chars, indexed by char.
///
/// # Note
/// - The other bytes have `INVALID_DIGIT`.
pub(crate) const fn radix_values<const RADIX: usize>(chars: &[u8; RADIX]) -> [u8; 256] {
    let mut values: [u8; 256] = [INVALID_DIGIT; 256];
    let mut i: usize = 0;
    while i < RADIX {
        values[chars[i] as usize] = i as u8;
        i += 1;
    }
    values
}

/// Decodes the data from a radix and gets the decoded length.
///
/// # Note
/// - It's `None` if the `target` is too short.
/// - Each leading zero char is decoded as a zero byte.
/// - The other chars are decoded as one big number.
/// - A char that is not a digit is decoded as the `0` digit.
/// - A `target` that is too short can be partly written.
#[inline]
pub(super) fn decode_radix<const RADIX: usize>(
    values: &[u8; 256],
    zero_char: u8,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let zeros: usize = data.iter().take_while(|c: &&u8| **c == zero_char).count();
    let bytes: &mut [MaybeUninit<u8>] = target.get_mut(zeros..)?;
    let len: usize = decode_number::<RADIX>(values, &data[zeros..], bytes)?;
    target[..zeros].fill(MaybeUninit::new(0));
    Some(zeros + len)
}

/// Decodes the digits of a number and gets the decoded length.
///
/// # Note
/// - It's `None` if the `target` is too short.
/// - The number goes through 32-bit limbs.
#[inline(always)]
fn decode_number<const RADIX: usize>(
    values: &[u8; 256],
    number: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let group_base: u64 = const { limb_base::<RADIX>() };
    let mut limbs: Limbs = Limbs::new(target);
    let (head, body): (&[u8], &[u8]) = number.split_at(number.len() % 5);
    if !head.is_empty() {
        let value: u64 = group_value::<RADIX>(values, head);
        limbs.update(value, 1 << 32, |_: u32, carry: u64| {
            (carry as u32, carry >> 32)
        })?;
    }
    for group in body.as_chunks::<5>().0 {
        let value: u64 = group_value::<RADIX>(values, group);
        limbs.update(value, 1 << 32, |limb: u32, carry: u64| {
            multiply(limb, group_base, carry)
        })?;
    }
    let top_len: usize = 4 - limbs.top().leading_zeros() as usize / 8;
    limbs.write(top_len, 4, write_limb)
}

/// Gets the value of a group of digits.
///
/// # Note
/// - The digits are from the most significant.
#[inline(always)]
fn group_value<const RADIX: usize>(values: &[u8; 256], group: &[u8]) -> u64 {
    // A radix of 5 digits in 30 bits is less than 64. Its values fit in `0x3F`.
    // `INVALID_DIGIT` has none of those bits. It's the `0` digit here.
    group.iter().fold(0, |value: u64, c: &u8| {
        value * RADIX as u64 + (values[*c as usize] & 0x3F) as u64
    })
}

/// Multiplies a limb by a base, adds a carry and gets the new limb and the carry out.
///
/// # Note
/// - The `carry` must be less than the `base`.
/// - The carry out is also less than the `base`.
#[inline(always)]
fn multiply(limb: u32, base: u64, carry: u64) -> (u32, u64) {
    // A limb is less than `2^32`. A base and a carry are less than `2^30`.
    // This keeps the product less than `2^63`.
    let product: u64 = limb as u64 * base + carry;
    (product as u32, product >> 32)
}

/// Writes the last bytes of a limb in big-endian order.
///
/// # Note
/// - There is one byte of the `limb` for each byte of the `target`.
#[inline(always)]
fn write_limb(limb: u32, target: &mut [MaybeUninit<u8>]) {
    for (target, b) in target.iter_mut().rev().zip(limb.to_le_bytes()) {
        target.write(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chars of the test radixes.
    ///
    /// # Note
    /// - Each radix uses the first chars.
    const CHARS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

    /// Decodes the data by multiplying it by the radix one digit at a time.
    ///
    /// # Note
    /// - Invalid chars are the `0` digit.
    fn reference(chars: &[u8], data: &[u8]) -> Vec<u8> {
        let radix: u32 = chars.len() as u32;
        let zeros: usize = data.iter().take_while(|c: &&u8| **c == chars[0]).count();
        let mut bytes: Vec<u8> = Vec::default();
        for c in &data[zeros..] {
            let mut carry: u32 = chars.iter().position(|a: &u8| a == c).unwrap_or(0) as u32;
            for b in &mut bytes {
                let value: u32 = *b as u32 * radix + carry;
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

    /// Gets the lengths of the test data.
    ///
    /// # Note
    /// - They are shorter under Miri. Miri is slow.
    fn test_lens() -> Vec<usize> {
        if cfg!(miri) {
            (0..=32).collect()
        } else {
            (0..=400).chain([1400]).collect()
        }
    }

    /// Gets pseudo-random chars.
    ///
    /// # Note
    /// - The first `zeros` chars are the zero char.
    /// - The chars include invalid chars if `invalid`.
    fn test_data(chars: &[u8], len: usize, zeros: usize, invalid: bool) -> Vec<u8> {
        let mut seed: u64 = len as u64 + 1;
        (0..len)
            .map(|i: usize| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let random: usize = (seed >> 33) as usize;
                match (i < zeros, invalid) {
                    (true, _) => chars[0],
                    (false, true) => random as u8,
                    (false, false) => chars[random % chars.len()],
                }
            })
            .collect()
    }

    /// Decodes the data as a vec.
    ///
    /// # Note
    /// - It's `None` if a target of the `target_len` is too short.
    fn decoded<const RADIX: usize>(
        chars: &[u8; RADIX],
        data: &[u8],
        target_len: usize,
    ) -> Option<Vec<u8>> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); target_len];
        let values: [u8; 256] = radix_values(chars);
        let len: usize = decode_radix::<RADIX>(&values, chars[0], data, &mut target)?;
        Some(
            target[..len]
                .iter()
                // SAFETY: The decoding wrote the first `len` bytes.
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect(),
        )
    }

    /// Checks the decoding from a radix against the [reference].
    fn check<const RADIX: usize>(chars: &[u8; RADIX]) {
        for len in test_lens() {
            for (zeros, invalid) in [(0, false), (1, false), (2, false), (len, false), (0, true)] {
                let data: Vec<u8> = test_data(chars, len, zeros.min(len), invalid);
                check_data(chars, &data);
            }
        }
    }

    /// Checks the decoding of the data against the [reference].
    ///
    /// # Note
    /// - It decodes to a longer target, an exact one and one that is 1 byte short.
    fn check_data<const RADIX: usize>(chars: &[u8; RADIX], data: &[u8]) {
        let expected: Vec<u8> = reference(chars, data);
        let len: usize = expected.len();
        let mut test_cases: Vec<(usize, Option<Vec<u8>>)> =
            vec![(len + 7, Some(expected.clone())), (len, Some(expected))];
        if let Some(short_len) = len.checked_sub(1) {
            test_cases.push((short_len, None));
        }
        for (target_len, expected) in test_cases {
            let result: Option<Vec<u8>> = decoded(chars, data, target_len);
            assert_eq!(
                result, expected,
                "radix={RADIX} data={data:?} target_len={target_len}"
            );
        }
    }

    #[test]
    fn maps_each_char_to_its_value() {
        let values: [u8; 256] = radix_values(CHARS);
        for c in 0u8..=255 {
            let expected: u8 = match CHARS.iter().position(|a: &u8| *a == c) {
                Some(value) => value as u8,
                None => INVALID_DIGIT,
            };
            assert_eq!(values[c as usize], expected, "c={c:#04X}");
        }
    }

    #[test]
    fn decodes_like_the_reference() {
        check::<36>(CHARS[..36].try_into().expect("the slice has 36 chars"));
        check::<58>(CHARS[..58].try_into().expect("the slice has 58 chars"));
        check::<62>(CHARS);
    }
}
