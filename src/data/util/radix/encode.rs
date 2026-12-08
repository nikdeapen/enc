use crate::data::util::radix::limbs::Limbs;
use core::mem::MaybeUninit;

/// Gets the base of a limb of 5 digits in the `RADIX`.
///
/// # Panics
/// - At compile time if the base is not less than `2^30`, which the limb arithmetic needs.
pub(crate) const fn limb_base<const RADIX: usize>() -> u64 {
    let base: u64 = (RADIX as u64).pow(5);
    assert!(base < 1 << 30, "5 digits must fit in 30 bits");
    base
}

/// Encodes the `data` into the `target` with the `chars` of the `RADIX`.
///
/// Returns the length of the encoded data, or `None` if the `target` is too short.
///
/// # Note
/// - Each leading zero byte is encoded as the zero char, & the other bytes are encoded as one big number.
/// - A `target` that is too short can be partly written.
#[inline]
pub(crate) fn encode_radix<const RADIX: usize>(
    chars: &[u8; RADIX],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let zeros: usize = data.iter().take_while(|b| **b == 0).count();
    let digits: &mut [MaybeUninit<u8>] = target.get_mut(zeros..)?;
    let len: usize = encode_number(chars, &data[zeros..], digits)?;
    target[..zeros].fill(MaybeUninit::new(chars[0]));
    Some(zeros + len)
}

/// Encodes the big-endian `number` into the `target` with the `chars`, through limbs of 5 digits.
///
/// Returns the length of the encoded number, or `None` if the `target` is too short.
#[inline(always)]
fn encode_number<const RADIX: usize>(
    chars: &[u8; RADIX],
    number: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let limb_base: u64 = const { limb_base::<RADIX>() };
    let mut limbs: Limbs = Limbs::new(target);
    for (bits, value) in chunks(number) {
        limbs.update(value, limb_base, |limb, carry| {
            shift(limb, bits, carry, limb_base)
        })?;
    }
    let top_len: usize = (0..5)
        .filter(|i| limbs.top() as u64 >= (RADIX as u64).pow(*i))
        .count();
    limbs.write(top_len, 5, |limb, target| write_limb(chars, limb, target))
}

/// Splits the big-endian `number` into values of up to 4 bytes, from the most significant, with their bit counts.
#[inline(always)]
fn chunks(number: &[u8]) -> impl Iterator<Item = (u32, u64)> + '_ {
    let (head, body): (&[u8], &[u8]) = number.split_at(number.len() % 4);
    let head_value: u64 = head.iter().fold(0, |value, b| (value << 8) | *b as u64);
    let head: Option<(u32, u64)> =
        (!head.is_empty()).then_some((head.len() as u32 * 8, head_value));
    let body: core::slice::Iter<[u8; 4]> = body.as_chunks::<4>().0.iter();
    head.into_iter()
        .chain(body.map(|chunk| (32, u32::from_be_bytes(*chunk) as u64)))
}

/// Shifts the `limb` of 5 digits by the `bits` & adds the `carry`, which has at most that many bits.
///
/// Returns the new limb & the carry out of it in the `limb_base`, which also has at most that many bits.
#[inline(always)]
fn shift(limb: u32, bits: u32, carry: u64, limb_base: u64) -> (u32, u64) {
    // A limb is less than `2^30` & a carry less than `2^32`, so this is less than `2^63`.
    let shifted: u64 = ((limb as u64) << bits) + carry;
    ((shifted % limb_base) as u32, shifted / limb_base)
}

/// Writes the last digits of the `limb` into the `target` as `chars`, one for each byte of the `target`.
#[inline(always)]
fn write_limb<const RADIX: usize>(chars: &[u8; RADIX], limb: u32, target: &mut [MaybeUninit<u8>]) {
    let mut limb: u32 = limb;
    for target in target.iter_mut().rev() {
        target.write(chars[limb as usize % RADIX]);
        limb /= RADIX as u32;
    }
}

#[cfg(test)]
mod tests {
    use crate::data::util::radix::encode::{encode_radix, limb_base};
    use core::mem::MaybeUninit;

    /// The chars of the test radixes: the first chars of this list.
    const CHARS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

    /// Encodes the `data` with the `chars` by dividing it by the radix one digit at a time.
    fn reference(chars: &[u8], data: &[u8]) -> Vec<u8> {
        let radix: u32 = chars.len() as u32;
        let zeros: usize = data.iter().take_while(|b| **b == 0).count();
        let mut number: Vec<u8> = data[zeros..].to_vec();
        let mut digits: Vec<u8> = Vec::default();
        while number.iter().any(|b| *b != 0) {
            let mut remainder: u32 = 0;
            for b in &mut number {
                let value: u32 = (remainder << 8) | *b as u32;
                *b = (value / radix) as u8;
                remainder = value % radix;
            }
            digits.push(chars[remainder as usize]);
        }
        digits.extend(core::iter::repeat_n(chars[0], zeros));
        digits.reverse();
        digits
    }

    /// Gets the lengths of the test data, which are shorter under Miri since it's slow.
    fn test_lens() -> Vec<usize> {
        if cfg!(miri) {
            (0..=24).collect()
        } else {
            (0..=300).chain([1000]).collect()
        }
    }

    /// Gets pseudo-random data of the `len`, with the `zeros` leading zero bytes.
    fn test_data(len: usize, zeros: usize) -> Vec<u8> {
        let mut seed: u64 = len as u64 + 1;
        (0..len)
            .map(|i| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                if i < zeros { 0 } else { (seed >> 33) as u8 }
            })
            .collect()
    }

    /// Encodes the `data` with the `chars` into a target of the `target_len`.
    fn encoded<const RADIX: usize>(
        chars: &[u8; RADIX],
        data: &[u8],
        target_len: usize,
    ) -> Option<Vec<u8>> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); target_len];
        let len: usize = encode_radix(chars, data, &mut target)?;
        Some(
            target[..len]
                .iter()
                // SAFETY: The encoding wrote the first `len` bytes.
                .map(|b| unsafe { b.assume_init() })
                .collect(),
        )
    }

    /// Checks the encoding of the `chars` against the reference, with targets of the exact & 1 less length.
    fn check<const RADIX: usize>(chars: &[u8; RADIX]) {
        for len in test_lens() {
            for zeros in [0, 1, 2, len] {
                let data: Vec<u8> = test_data(len, zeros.min(len));
                let expected: Vec<u8> = reference(chars, &data);
                let encoded_len: usize = expected.len();
                assert_eq!(
                    encoded(chars, &data, encoded_len + 7),
                    Some(expected.clone()),
                    "radix={RADIX} data={data:?}"
                );
                assert_eq!(
                    encoded(chars, &data, encoded_len),
                    Some(expected.clone()),
                    "radix={RADIX} data={data:?}"
                );
                if let Some(short_len) = encoded_len.checked_sub(1) {
                    assert_eq!(
                        encoded(chars, &data, short_len),
                        None,
                        "radix={RADIX} data={data:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn fn_limb_base() {
        assert_eq!(limb_base::<36>(), 60_466_176);
        assert_eq!(limb_base::<58>(), 656_356_768);
        assert_eq!(limb_base::<62>(), 916_132_832);
    }

    #[test]
    fn fn_encode_radix() {
        check::<36>(CHARS[..36].try_into().unwrap());
        check::<58>(CHARS[..58].try_into().unwrap());
        check::<62>(CHARS);
    }
}
