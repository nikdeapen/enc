use crate::base_64::Base64;
use crate::base_64::simd::decode_blocks;
use core::mem::MaybeUninit;

/// The shifts from the letters and digits to their 6-bit values, by high nibble.
///
/// # Note
/// - A char decodes as `(c + SHIFTS[c >> 4]) & 0x3F`, so it decodes the same on every target.
/// - The 63rd and 64th chars are decoded by comparison, since a config can put them in any row.
pub(crate) const SHIFTS: [u8; 16] = [
    0,
    0,
    0,
    4,
    b'A'.wrapping_neg(),
    b'A'.wrapping_neg(),
    (b'a' - 26).wrapping_neg(),
    (b'a' - 26).wrapping_neg(),
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];

/// The values of every char in the standard config, so the scalar decoding doesn't compute them.
static STANDARD_VALUES: [u8; 256] = values(&Base64::STANDARD);

/// The values of every char in the URL-safe config, so the scalar decoding doesn't compute them.
static URL_SAFE_VALUES: [u8; 256] = values(&Base64::URL_SAFE);

/// Gets the values of every char in the `base_64` config.
const fn values(base_64: &Base64) -> [u8; 256] {
    let mut values: [u8; 256] = [0; 256];
    let mut c: usize = 0;
    while c < 256 {
        values[c] = base_64.decode_char(c as u8);
        c += 1;
    }
    values
}

/// Gets the length of `len` unpadded chars decoded.
///
/// # Note
/// - The `len` must not be 1 more than a multiple of 4.
#[inline(always)]
pub(crate) const fn decoded_len(len: usize) -> usize {
    len / 4 * 3 + (len % 4).saturating_sub(1)
}

/// Decodes the unpadded `data` into the `target` with the `base_64` config.
///
/// # Note
/// - The `data` length must not be 1 more than a multiple of 4.
/// - The `target` length must be exactly the decoded length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn decode(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_ne!(data.len() % 4, 1);
    debug_assert_eq!(target.len(), decoded_len(data.len()));

    let decoded: usize = decode_blocks(base_64, data, target);
    decode_rest(
        base_64,
        &data[decoded..],
        &mut target[decoded_len(decoded)..],
    );
}

/// Decodes the unpadded `rest` of the data into the `target` one group at a time.
#[inline(always)]
fn decode_rest(base_64: &Base64, rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    if rest.is_empty() {
        return;
    }

    if base_64.is_same_chars_as(&Base64::STANDARD) {
        decode_rest_with(|c| STANDARD_VALUES[c as usize], rest, target);
    } else if base_64.is_same_chars_as(&Base64::URL_SAFE) {
        decode_rest_with(|c| URL_SAFE_VALUES[c as usize], rest, target);
    } else {
        decode_rest_with(|c| base_64.decode_char(c), rest, target);
    }
}

/// Decodes the unpadded `rest` of the data into the `target` one group at a time.
///
/// The chars are decoded with the `decode_char` fn.
#[inline(always)]
fn decode_rest_with<F>(decode_char: F, rest: &[u8], target: &mut [MaybeUninit<u8>])
where
    F: Fn(u8) -> u8 + Copy,
{
    let (groups, last): (&[[u8; 4]], &[u8]) = rest.as_chunks::<4>();
    let (group_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(groups.len() * 3);
    for (group, target) in groups.iter().zip(group_targets.as_chunks_mut::<3>().0) {
        *target = decode_group(decode_char, *group).map(MaybeUninit::new);
    }

    // An `A` decodes as 0 in every config.
    // So it fills the group without changing the decoded bytes.
    let last: [u8; 4] = match *last {
        [a, b] => [a, b, b'A', b'A'],
        [a, b, c] => [a, b, c, b'A'],
        _ => return,
    };
    for (target, b) in last_target.iter_mut().zip(decode_group(decode_char, last)) {
        target.write(b);
    }
}

/// Decodes the 4 chars of the `group` as 3 bytes, with the `decode_char` fn.
#[inline(always)]
fn decode_group<F>(decode_char: F, group: [u8; 4]) -> [u8; 3]
where
    F: Fn(u8) -> u8,
{
    let [a, b, c, d]: [u8; 4] = group.map(decode_char);
    [(a << 2) | (b >> 4), (b << 4) | (c >> 2), (c << 6) | d]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The configs to test.
    const CONFIGS: [Base64; 3] = [
        Base64::STANDARD,
        Base64::URL_SAFE,
        Base64::new(b'!', b'@', Some(b'#')).expect("the config is valid"),
    ];

    /// Gets 1024 random bytes and then every byte value.
    fn random_data() -> Vec<u8> {
        let mut seed: u32 = 1;
        (0..1024)
            .map(|_: usize| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .chain(0..=255)
            .collect()
    }

    /// Decodes the unpadded `data` with the `base_64` config.
    fn decoded(base_64: &Base64, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(data.len())];
        decode(base_64, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Decodes the unpadded `data` one group at a time with the `base_64` config.
    fn expected(base_64: &Base64, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(data.len())];
        decode_rest_with(|c: u8| base_64.decode_char(c), data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Checks if slices of the `data` decode the same with SIMD as one group at a time.
    fn assert_decodes_like_groups(base_64: &Base64, data: &[u8]) {
        // Every valid length up to a few blocks, with every tail length.
        // The longer loops of the SSSE3 kernel only run on a CPU without AVX2.
        for len in (0..=200).filter(|len: &usize| len % 4 != 1) {
            for start in [0, 1, 7] {
                let data: &[u8] = &data[start..start + len];
                assert_eq!(
                    decoded(base_64, data),
                    expected(base_64, data),
                    "base_64={base_64:?} data={data:?}"
                );
            }
        }
        let data: &[u8] = &data[..data.len() / 4 * 4];
        assert_eq!(
            decoded(base_64, data),
            expected(base_64, data),
            "base_64={base_64:?} data={data:?}"
        );
    }

    #[test]
    fn maps_each_char_to_its_value() {
        for c in 0u8..=255 {
            let standard: u8 = Base64::STANDARD.decode_char(c);
            let url_safe: u8 = Base64::URL_SAFE.decode_char(c);
            assert_eq!(STANDARD_VALUES[c as usize], standard, "c={c:#04X}");
            assert_eq!(URL_SAFE_VALUES[c as usize], url_safe, "c={c:#04X}");
        }
    }

    #[test]
    fn decodes_the_same_with_the_static_tables() {
        // The static tables and the computed values must decode the same.
        // This is checked for the configs with tables.
        let data: Vec<u8> = (0u8..=255).collect();
        for base_64 in [Base64::STANDARD, Base64::URL_SAFE] {
            let data: &[u8] = &data[..data.len() / 4 * 4];
            let mut target: Vec<MaybeUninit<u8>> =
                vec![MaybeUninit::uninit(); decoded_len(data.len())];
            decode_rest(&base_64, data, &mut target);
            // SAFETY: Every byte was initialized above.
            let decoded: Vec<u8> = target
                .iter()
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect();
            assert_eq!(decoded, expected(&base_64, data), "base_64={base_64:?}");
        }
    }

    #[test]
    fn decodes_each_char_as_its_value() {
        for base_64 in CONFIGS {
            for (value, c) in base_64.chars().iter().enumerate() {
                assert_eq!(
                    base_64.decode_char(*c),
                    value as u8,
                    "base_64={base_64:?} c={c:#04X}"
                );
            }
        }
    }

    #[test]
    fn decodes_data_like_single_groups() {
        // Every byte value is in the data.
        // So the SIMD decoding must match the scalar one for invalid data too.
        let random: Vec<u8> = random_data();
        let mut valid: Vec<u8> = vec![0; Base64::STANDARD.encoded_len(&random)];
        Base64::STANDARD
            .encode_to_slice(&random, &mut valid)
            .expect("the target is long enough");
        for base_64 in CONFIGS {
            assert_decodes_like_groups(&base_64, &random);
            assert_decodes_like_groups(&base_64, &valid);
        }
    }
}
