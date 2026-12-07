use crate::data::base_58::limbs::Limbs;
use core::mem::MaybeUninit;

/// The base of a limb: 5 base-58 digits, which is less than `2^30`.
const LIMB_BASE: u64 = 58u64.pow(5);

/// Gets an upper bound of the number of digits of `len` bytes, or `usize::MAX` if it overflows.
///
/// # Note
/// - A byte holds `log58(256) = 1.3657` digits, so `1.37` digits per byte is less than 1% more.
#[inline(always)]
pub(crate) const fn max_digits(len: usize) -> usize {
    match len.checked_mul(137) {
        Some(len) => len.div_ceil(100),
        None => usize::MAX,
    }
}

/// Encodes the `data` into the `target` with the `chars`.
///
/// Returns the length of the encoded data, or `None` if the `target` is too short.
///
/// # Note
/// - Each leading zero byte is encoded as the zero char, & the other bytes are encoded as one big number.
/// - A `target` that is too short can be partly written.
#[inline]
pub(crate) fn encode(
    chars: &[u8; 58],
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
fn encode_number(chars: &[u8; 58], number: &[u8], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
    let mut limbs: Limbs = Limbs::new(target);
    for (bits, value) in chunks(number) {
        limbs.update(value, LIMB_BASE, |limb, carry| shift(limb, bits, carry))?;
    }
    let top_len: usize = (0..5)
        .filter(|i| limbs.top() as u64 >= 58u64.pow(*i))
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
    let body = body.as_chunks::<4>().0.iter();
    head.into_iter()
        .chain(body.map(|chunk| (32, u32::from_be_bytes(*chunk) as u64)))
}

/// Shifts the `limb` of 5 digits by the `bits` & adds the `carry`, which has at most that many bits.
///
/// Returns the new limb & the carry out of it, which also has at most that many bits.
#[inline(always)]
fn shift(limb: u32, bits: u32, carry: u64) -> (u32, u64) {
    // A limb is less than `2^30` & a carry less than `2^32`, so this is less than `2^63`.
    let shifted: u64 = ((limb as u64) << bits) + carry;
    ((shifted % LIMB_BASE) as u32, shifted / LIMB_BASE)
}

/// Writes the last digits of the `limb` into the `target` as `chars`, one for each byte of the `target`.
#[inline(always)]
fn write_limb(chars: &[u8; 58], limb: u32, target: &mut [MaybeUninit<u8>]) {
    let mut limb: u32 = limb;
    for target in target.iter_mut().rev() {
        target.write(chars[(limb % 58) as usize]);
        limb /= 58;
    }
}

#[cfg(test)]
mod tests {
    use crate::base_58::{Alphabet, Base58};
    use crate::data::base_58::encode::{encode, max_digits};
    use core::mem::MaybeUninit;

    /// Encodes the `data` with Bitcoin chars by dividing it by 58 one digit at a time.
    fn reference(data: &[u8]) -> Vec<u8> {
        let chars: &[u8; 58] = Alphabet::Bitcoin.chars();
        let zeros: usize = data.iter().take_while(|b| **b == 0).count();
        let mut number: Vec<u8> = data[zeros..].to_vec();
        let mut digits: Vec<u8> = Vec::default();
        while number.iter().any(|b| *b != 0) {
            let mut remainder: u32 = 0;
            for b in &mut number {
                let value: u32 = (remainder << 8) | *b as u32;
                *b = (value / 58) as u8;
                remainder = value % 58;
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

    /// Encodes the `data` into a target of the `target_len`.
    fn encoded(data: &[u8], target_len: usize) -> Option<Vec<u8>> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); target_len];
        let len: usize = encode(Alphabet::Bitcoin.chars(), data, &mut target)?;
        Some(
            target[..len]
                .iter()
                .map(|b| unsafe { b.assume_init() })
                .collect(),
        )
    }

    #[test]
    fn fn_max_digits() {
        // A byte holds `log58(256)` digits, so `n` bytes hold at most `ceil(n * log58(256))` digits.
        for len in 0..=10_000 {
            let digits: usize = (len as f64 * 256f64.log(58.0)).ceil() as usize;
            assert!(max_digits(len) >= digits, "len={len}");
        }
        assert_eq!(max_digits(usize::MAX), usize::MAX);
    }

    #[test]
    fn fn_encode() {
        for len in test_lens() {
            for zeros in [0, 1, 2, len] {
                let data: Vec<u8> = test_data(len, zeros.min(len));
                let expected: Vec<u8> = reference(&data);
                let max_len: usize = Base58::BITCOIN.encoded_len(&data);
                assert_eq!(
                    encoded(&data, max_len),
                    Some(expected.clone()),
                    "data={data:?}"
                );
                assert_eq!(
                    encoded(&data, expected.len()),
                    Some(expected.clone()),
                    "data={data:?}"
                );
                if let Some(short_len) = expected.len().checked_sub(1) {
                    assert_eq!(encoded(&data, short_len), None, "data={data:?}");
                }
            }
        }
    }
}
