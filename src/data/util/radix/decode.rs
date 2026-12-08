use crate::data::util::radix::encode::limb_base;
use crate::data::util::radix::limbs::Limbs;
use core::mem::MaybeUninit;

/// The value of a char that is not a digit.
///
/// # Note
/// - It has the top bit, so it's not a value, & it has none of the bits of the values, so it decodes as `0`.
pub(crate) const INVALID_DIGIT: u8 = 0x80;

/// Creates the values of the `chars`, indexed by char, with `INVALID_DIGIT` for the other bytes.
pub(crate) const fn radix_values<const RADIX: usize>(chars: &[u8; RADIX]) -> [u8; 256] {
    let mut values: [u8; 256] = [INVALID_DIGIT; 256];
    let mut i: usize = 0;
    while i < RADIX {
        values[chars[i] as usize] = i as u8;
        i += 1;
    }
    values
}

/// Decodes the `data` into the `target` with the char `values` of the `RADIX`.
///
/// Returns the length of the decoded data, or `None` if the `target` is too short.
///
/// # Note
/// - Each leading zero char is decoded as a zero byte, & the other chars are decoded as one big number.
/// - A char that is not a digit is decoded as the `0` digit.
/// - A `target` that is too short can be partly written.
#[inline]
pub(crate) fn decode_radix<const RADIX: usize>(
    values: &[u8; 256],
    zero_char: u8,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let zeros: usize = data.iter().take_while(|c| **c == zero_char).count();
    let bytes: &mut [MaybeUninit<u8>] = target.get_mut(zeros..)?;
    let len: usize = decode_number::<RADIX>(values, &data[zeros..], bytes)?;
    target[..zeros].fill(MaybeUninit::new(0));
    Some(zeros + len)
}

/// Decodes the digits of the `number` into the `target` with the char `values`, through 32-bit limbs.
///
/// Returns the length of the decoded number, or `None` if the `target` is too short.
#[inline(always)]
fn decode_number<const RADIX: usize>(
    values: &[u8; 256],
    number: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let mut limbs: Limbs = Limbs::new(target);
    for (base, value) in groups::<RADIX>(values, number) {
        limbs.update(value, 1 << 32, |limb, carry| multiply(limb, base, carry))?;
    }
    let top_len: usize = 4 - limbs.top().leading_zeros() as usize / 8;
    limbs.write(top_len, 4, write_limb)
}

/// Splits the `number` into the values of groups of up to 5 digits, from the most significant, with their bases.
#[inline(always)]
fn groups<'a, const RADIX: usize>(
    values: &'a [u8; 256],
    number: &'a [u8],
) -> impl Iterator<Item = (u64, u64)> + 'a {
    let group_base: u64 = const { limb_base::<RADIX>() };
    let (head, body): (&[u8], &[u8]) = number.split_at(number.len() % 5);
    let head: Option<(u64, u64)> = (!head.is_empty()).then(|| {
        let base: u64 = (RADIX as u64).pow(head.len() as u32);
        (base, group_value::<RADIX>(values, head))
    });
    let body: core::slice::Iter<[u8; 5]> = body.as_chunks::<5>().0.iter();
    head.into_iter()
        .chain(body.map(move |group| (group_base, group_value::<RADIX>(values, group))))
}

/// Gets the value of the digits of the `group`, from the most significant.
#[inline(always)]
fn group_value<const RADIX: usize>(values: &[u8; 256], group: &[u8]) -> u64 {
    // A radix of 5 digits in 30 bits is less than 64, so `INVALID_DIGIT` has none of the bits of the values & is the `0` digit.
    group.iter().fold(0, |value, c| {
        value * RADIX as u64 + (values[*c as usize] & 0x3F) as u64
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
    use crate::data::util::radix::decode::{INVALID_DIGIT, decode_radix, radix_values};
    use core::mem::MaybeUninit;

    /// The chars of the test radixes: the first chars of this list.
    const CHARS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

    /// Decodes the `data` by multiplying it by the radix one digit at a time, with invalid chars as the `0` digit.
    fn reference(chars: &[u8], data: &[u8]) -> Vec<u8> {
        let radix: u32 = chars.len() as u32;
        let zeros: usize = data.iter().take_while(|c| **c == chars[0]).count();
        let mut bytes: Vec<u8> = Vec::default();
        for c in &data[zeros..] {
            let mut carry: u32 = chars.iter().position(|a| a == c).unwrap_or(0) as u32;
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

    /// Gets the lengths of the test data, which are shorter under Miri since it's slow.
    fn test_lens() -> Vec<usize> {
        if cfg!(miri) {
            (0..=32).collect()
        } else {
            (0..=400).chain([1400]).collect()
        }
    }

    /// Gets pseudo-random chars of the `len`, with the `zeros` leading zero chars, & invalid chars if `invalid`.
    fn test_data(chars: &[u8], len: usize, zeros: usize, invalid: bool) -> Vec<u8> {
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
                    (false, false) => chars[random % chars.len()],
                }
            })
            .collect()
    }

    /// Decodes the `data` with the `chars` into a target of the `target_len`.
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
                .map(|b| unsafe { b.assume_init() })
                .collect(),
        )
    }

    /// Checks the decoding of the `chars` against the reference, with targets of the exact & 1 less length.
    fn check<const RADIX: usize>(chars: &[u8; RADIX]) {
        for len in test_lens() {
            for (zeros, invalid) in [(0, false), (1, false), (2, false), (len, false), (0, true)] {
                let data: Vec<u8> = test_data(chars, len, zeros.min(len), invalid);
                let expected: Vec<u8> = reference(chars, &data);
                let decoded_len: usize = expected.len();
                assert_eq!(
                    decoded(chars, &data, decoded_len + 7),
                    Some(expected.clone()),
                    "radix={RADIX} data={data:?}"
                );
                assert_eq!(
                    decoded(chars, &data, decoded_len),
                    Some(expected.clone()),
                    "radix={RADIX} data={data:?}"
                );
                if let Some(short_len) = decoded_len.checked_sub(1) {
                    assert_eq!(
                        decoded(chars, &data, short_len),
                        None,
                        "radix={RADIX} data={data:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn fn_radix_values() {
        let values: [u8; 256] = radix_values(CHARS);
        for c in 0u8..=255 {
            let expected: u8 = match CHARS.iter().position(|a| *a == c) {
                Some(value) => value as u8,
                None => INVALID_DIGIT,
            };
            assert_eq!(values[c as usize], expected, "c={c:#04X}");
        }
    }

    #[test]
    fn fn_decode_radix() {
        check::<36>(CHARS[..36].try_into().unwrap());
        check::<58>(CHARS[..58].try_into().unwrap());
        check::<62>(CHARS);
    }
}
