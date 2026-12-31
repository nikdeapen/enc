use crate::bech32::Variant;

/// The generators of the checksum. There is one for each of its top 5 bits.
const GENERATORS: [u32; 5] = [
    0x3B6A_57B2,
    0x2650_8E6D,
    0x1EA1_19FA,
    0x3D42_33DD,
    0x2A14_62B3,
];

/// The XOR of the generators of the set bits of the top 5 bits, indexed by the top 5 bits.
const GENERATOR_XORS: [u32; 32] = generator_xors();

/// The XOR of what 2 steps add for the top 10 bits, indexed by the top 10 bits.
static PAIR_XORS: [u32; 1024] = pair_xors();

/// Creates the XOR of the generators of the set bits of each 5 bits.
const fn generator_xors() -> [u32; 32] {
    let mut xors: [u32; 32] = [0; 32];
    let mut top: usize = 0;
    while top < 32 {
        let mut bit: usize = 0;
        while bit < 5 {
            if (top >> bit) & 1 == 1 {
                xors[top] ^= GENERATORS[bit];
            }
            bit += 1;
        }
        top += 1;
    }
    xors
}

/// Creates the XOR of what 2 steps add for each top 10 bits.
///
/// # Note
/// - What they add is linear in the bits.
const fn pair_xors() -> [u32; 1024] {
    let mut pair_xors: [u32; 1024] = [0; 1024];
    let mut top: usize = 0;
    while top < 1024 {
        let first: u32 = GENERATOR_XORS[top >> 5];
        let second: u32 = GENERATOR_XORS[(top & 31) ^ (first >> 25) as usize];
        pair_xors[top] = ((first & 0x01FF_FFFF) << 5) ^ second;
        top += 1;
    }
    pair_xors
}

/// Steps a 30-bit checksum with a pair of 5-bit values.
///
/// # Note
/// - It's the same as 2 calls of [step].
#[inline(always)]
pub(super) fn step_pair(checksum: u32, first: u8, second: u8) -> u32 {
    let top: usize = (checksum >> 20) as usize & 1023;
    ((checksum & 0x000F_FFFF) << 10) ^ ((first as u32) << 5) ^ (second as u32) ^ PAIR_XORS[top]
}

/// Steps a 30-bit checksum with a 5-bit value.
#[inline(always)]
pub(super) const fn step(checksum: u32, value: u8) -> u32 {
    let top: usize = (checksum >> 25) as usize & 31;
    ((checksum & 0x01FF_FFFF) << 5) ^ (value as u32) ^ GENERATOR_XORS[top]
}

/// Gets the checksum of the human-readable part in lowercase.
///
/// # Note
/// - The checksum of the data starts from it.
#[inline]
pub(super) const fn hrp_checksum(hrp: &[u8]) -> u32 {
    let mut checksum: u32 = 1;
    let mut i: usize = 0;
    while i < hrp.len() {
        checksum = step(checksum, hrp[i].to_ascii_lowercase() >> 5);
        i += 1;
    }
    checksum = step(checksum, 0);
    let mut i: usize = 0;
    while i < hrp.len() {
        checksum = step(checksum, hrp[i].to_ascii_lowercase() & 31);
        i += 1;
    }
    checksum
}

/// Gets the 6 values of the checksum at the end of the data.
///
/// # Note
/// - The `checksum` must already be stepped with the values of the data.
#[inline(always)]
pub(super) fn checksum_values(checksum: u32, variant: Variant) -> [u8; 6] {
    let mut checksum: u32 = checksum;
    for _ in 0..6 {
        checksum = step(checksum, 0);
    }
    checksum ^= variant.constant();
    core::array::from_fn(|i: usize| ((checksum >> (25 - 5 * i)) & 31) as u8)
}

#[cfg(test)]
mod tests {
    use crate::bech32::Variant;
    use crate::bech32::checksum::{checksum_values, hrp_checksum, step, step_pair};

    /// Steps the checksum bit by bit, like the reference code of BIP-173.
    fn reference_step(checksum: u32, value: u8) -> u32 {
        const GENERATORS: [u32; 5] = [
            0x3B6A_57B2,
            0x2650_8E6D,
            0x1EA1_19FA,
            0x3D42_33DD,
            0x2A14_62B3,
        ];
        let top: u32 = checksum >> 25;
        let mut checksum: u32 = ((checksum & 0x01FF_FFFF) << 5) ^ value as u32;
        for (bit, generator) in GENERATORS.iter().enumerate() {
            if (top >> bit) & 1 == 1 {
                checksum ^= generator;
            }
        }
        checksum
    }

    #[test]
    fn fn_step() {
        let mut checksum: u32 = 1;
        for i in 0..10_000u32 {
            let value: u8 = (i.wrapping_mul(2_654_435_761) >> 27) as u8;
            let expected: u32 = reference_step(checksum, value);
            checksum = step(checksum, value);
            assert_eq!(checksum, expected, "i={i}");
        }
    }

    #[test]
    fn fn_step_pair() {
        let mut checksum: u32 = 1;
        for i in 0..10_000u32 {
            let first: u8 = (i.wrapping_mul(2_654_435_761) >> 27) as u8;
            let second: u8 = (i.wrapping_mul(2_246_822_519) >> 27) as u8;
            let expected: u32 = step(step(checksum, first), second);
            checksum = step_pair(checksum, first, second);
            assert_eq!(checksum, expected, "i={i}");
        }
    }

    #[test]
    fn fn_checksum_values() {
        // The checksum of `a1` with no data, from the test vectors of BIP-173 and BIP-350.
        let test_cases: &[(Variant, [u8; 6])] = &[
            (Variant::Bech32, [10, 28, 25, 31, 20, 31]),
            (Variant::Bech32m, [31, 0, 9, 19, 17, 29]),
        ];
        for (variant, expected) in test_cases {
            assert_eq!(
                checksum_values(hrp_checksum(b"a"), *variant),
                *expected,
                "variant={variant:?}"
            );
        }
    }
}
