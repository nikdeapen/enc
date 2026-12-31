use crate::util::radix::Limbs;
use core::mem::MaybeUninit;

/// Gets the base of a limb of 5 digits.
///
/// # Panics
/// - At compile time if the base is not less than `2^30`. The limb arithmetic needs a smaller base.
pub(super) const fn limb_base<const RADIX: usize>() -> u64 {
    let base: u64 = (RADIX as u64).pow(5);
    assert!(base < 1 << 30, "5 digits must fit in 30 bits");
    base
}

/// Encodes the data in a radix and gets the encoded length.
///
/// # Note
/// - It's `None` if the `target` is too short.
/// - Each leading zero byte is encoded as the zero char.
/// - The other bytes are encoded as one big number.
/// - A `target` that is too short can be partly written.
#[inline]
pub(super) fn encode_radix<const RADIX: usize>(
    chars: &[u8; RADIX],
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let zeros: usize = data.iter().take_while(|b: &&u8| **b == 0).count();
    let digits: &mut [MaybeUninit<u8>] = target.get_mut(zeros..)?;
    let len: usize = encode_number(chars, &data[zeros..], digits)?;
    target[..zeros].fill(MaybeUninit::new(chars[0]));
    Some(zeros + len)
}

/// Encodes a big-endian number and gets the encoded length.
///
/// # Note
/// - It's `None` if the `target` is too short.
/// - The number goes through limbs of 5 digits.
#[inline(always)]
fn encode_number<const RADIX: usize>(
    chars: &[u8; RADIX],
    number: &[u8],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    let limb_base: u64 = const { limb_base::<RADIX>() };
    let mut limbs: Limbs = Limbs::new(target);
    let (head, body): (&[u8], &[u8]) = number.split_at(number.len() % 4);
    if !head.is_empty() {
        let value: u64 = head
            .iter()
            .fold(0, |value: u64, b: &u8| (value << 8) | *b as u64);
        limbs.update(value, limb_base, |_: u32, carry: u64| {
            ((carry % limb_base) as u32, carry / limb_base)
        })?;
    }
    for chunk in body.as_chunks::<4>().0 {
        let value: u64 = u32::from_be_bytes(*chunk) as u64;
        limbs.update(value, limb_base, |limb: u32, carry: u64| {
            shift(limb, carry, limb_base)
        })?;
    }
    let top_len: usize = (0..5)
        .filter(|i: &u32| limbs.top() as u64 >= (RADIX as u64).pow(*i))
        .count();
    limbs.write(top_len, 5, |limb: u32, target: &mut [MaybeUninit<u8>]| {
        write_limb(chars, limb, target)
    })
}

/// Shifts a limb of 5 digits by 32 bits, adds a carry and gets the new limb and the carry out.
///
/// # Note
/// - The `limb_base` splits the result into the new limb and the carry out.
/// - The `carry` must fit in 32 bits.
/// - The carry out also fits in 32 bits.
#[inline(always)]
fn shift(limb: u32, carry: u64, limb_base: u64) -> (u32, u64) {
    // A limb is less than `2^30`. A carry is less than `2^32`. This keeps the sum less than `2^63`.
    let shifted: u64 = ((limb as u64) << 32) + carry;
    ((shifted % limb_base) as u32, shifted / limb_base)
}

/// Writes the last digits of a limb as chars.
///
/// # Note
/// - There is one digit for each byte of the `target`.
#[inline(always)]
fn write_limb<const RADIX: usize>(chars: &[u8; RADIX], limb: u32, target: &mut [MaybeUninit<u8>]) {
    let mut limb: u32 = limb;
    for target in target.iter_mut().rev() {
        target.write(chars[(limb % RADIX as u32) as usize]);
        limb /= RADIX as u32;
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

    /// Encodes the data by dividing it by the radix one digit at a time.
    fn reference(chars: &[u8], data: &[u8]) -> Vec<u8> {
        let radix: u32 = chars.len() as u32;
        let zeros: usize = data.iter().take_while(|b: &&u8| **b == 0).count();
        let mut number: Vec<u8> = data[zeros..].to_vec();
        let mut digits: Vec<u8> = Vec::default();
        while number.iter().any(|b: &u8| *b != 0) {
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

    /// Gets the lengths of the test data.
    ///
    /// # Note
    /// - They are shorter under Miri. Miri is slow.
    fn test_lens() -> Vec<usize> {
        if cfg!(miri) {
            (0..=24).collect()
        } else {
            (0..=300).chain([1000]).collect()
        }
    }

    /// Gets pseudo-random data.
    ///
    /// # Note
    /// - The first `zeros` bytes are zero.
    fn test_data(len: usize, zeros: usize) -> Vec<u8> {
        let mut seed: u64 = len as u64 + 1;
        (0..len)
            .map(|i: usize| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                if i < zeros { 0 } else { (seed >> 33) as u8 }
            })
            .collect()
    }

    /// Encodes the data as a vec.
    ///
    /// # Note
    /// - It's `None` if a target of the `target_len` is too short.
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
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect(),
        )
    }

    /// Checks the encoding in a radix against the [reference].
    fn check<const RADIX: usize>(chars: &[u8; RADIX]) {
        for len in test_lens() {
            for zeros in [0, 1, 2, len] {
                let data: Vec<u8> = test_data(len, zeros.min(len));
                check_data(chars, &data);
            }
        }
    }

    /// Checks the encoding of the data against the [reference].
    ///
    /// # Note
    /// - It encodes to a longer target, an exact one and one that is 1 byte short.
    fn check_data<const RADIX: usize>(chars: &[u8; RADIX], data: &[u8]) {
        let expected: Vec<u8> = reference(chars, data);
        let len: usize = expected.len();
        let mut test_cases: Vec<(usize, Option<Vec<u8>>)> =
            vec![(len + 7, Some(expected.clone())), (len, Some(expected))];
        if let Some(short_len) = len.checked_sub(1) {
            test_cases.push((short_len, None));
        }
        for (target_len, expected) in test_cases {
            let result: Option<Vec<u8>> = encoded(chars, data, target_len);
            assert_eq!(
                result, expected,
                "radix={RADIX} data={data:?} target_len={target_len}"
            );
        }
    }

    #[test]
    fn gets_the_base_of_a_limb() {
        assert_eq!(limb_base::<36>(), 60_466_176);
        assert_eq!(limb_base::<58>(), 656_356_768);
        assert_eq!(limb_base::<62>(), 916_132_832);
    }

    #[test]
    fn encodes_like_the_reference() {
        check::<36>(CHARS[..36].try_into().expect("the slice has 36 chars"));
        check::<58>(CHARS[..58].try_into().expect("the slice has 58 chars"));
        check::<62>(CHARS);
    }
}
