use crate::Case;
use crate::base_32::alphabet::{CROCKFORD_ALIASES, CROCKFORD_HYPHEN};
use crate::base_32::simd::decode_blocks;
use crate::base_32::{Alphabet, Base32};
use core::mem::MaybeUninit;

/// The shifts from the standard chars in either case to their 5-bit values, by high nibble.
pub(crate) const STANDARD_SHIFTS: [u8; 16] = shifts(b'2' - 26, b'A');

/// The shifts from the extended hex chars in either case to their 5-bit values, by high nibble.
pub(crate) const HEX_SHIFTS: [u8; 16] = shifts(b'0', b'A' - 10);

/// Creates the shifts from the chars to their 5-bit values, by high nibble.
///
/// # Note
/// - The `digit` and `letter` are the chars of the value `0` in their rows.
/// - The rows are the digits and the uppercase letters.
/// - A char decodes as `(c + shifts[c >> 4]) & 0x1F`, so it decodes the same on every target.
const fn shifts(digit: u8, letter: u8) -> [u8; 16] {
    let lower: u8 = letter + 0x20;
    let mut shifts: [u8; 16] = [0; 16];
    shifts[3] = digit.wrapping_neg();
    shifts[4] = letter.wrapping_neg();
    shifts[5] = letter.wrapping_neg();
    shifts[6] = lower.wrapping_neg();
    shifts[7] = lower.wrapping_neg();
    shifts
}

/// The values of the Crockford chars in either case and of its aliases, by `lookup_index`.
pub(crate) const CROCKFORD_LOOKUP: [u8; 64] = lookup(Alphabet::Crockford);

/// The values of the z-base-32 chars in either case, by `lookup_index`.
pub(crate) const Z_BASE_32_LOOKUP: [u8; 64] = lookup(Alphabet::ZBase32);

/// Gets the index of the char `c` in a lookup.
///
/// The index is its low 5 bits, and bit 5 for a letter, so both cases get the same index.
///
/// # Note
/// - The digits are at 16 to 25 and the letters at 33 to 58.
/// - So only chars that no alphabet has are below 16.
#[inline(always)]
pub(crate) const fn lookup_index(c: u8) -> u8 {
    (c & 0x1F) | ((c & 0x40) >> 1)
}

/// Creates the values of the `alphabet` chars in either case and of its aliases.
///
/// The values are by `lookup_index`.
///
/// # Note
/// - The other indexes are `0`, so the SIMD decoders can skip the lookups below 16.
const fn lookup(alphabet: Alphabet) -> [u8; 64] {
    let chars: &[u8; 32] = alphabet.chars(Case::Upper);
    let mut lookup: [u8; 64] = [0; 64];
    let mut i: usize = 0;
    while i < 32 {
        lookup[lookup_index(chars[i]) as usize] = i as u8;
        i += 1;
    }
    if matches!(alphabet, Alphabet::Crockford) {
        let mut i: usize = 0;
        while i < CROCKFORD_ALIASES.len() {
            let (alias, value): (u8, u8) = CROCKFORD_ALIASES[i];
            lookup[lookup_index(alias) as usize] = value;
            i += 1;
        }
    }
    lookup
}

/// Gets the length of `len` unpadded chars decoded.
///
/// # Note
/// - The `len` must not be 1, 3 or 6 more than a multiple of 8.
#[inline(always)]
pub(crate) const fn decoded_len(len: usize) -> usize {
    len / 8 * 5 + len % 8 * 5 / 8
}

/// Decodes the `data` into the `target` with the `base_32` config.
///
/// # Note
/// - The `data` must be unpadded.
/// - The `data` length must not be 1, 3 or 6 more than a multiple of 8.
/// - The `target` length must be exactly the decoded length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn decode(base_32: &Base32, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert!(!matches!(data.len() % 8, 1 | 3 | 6));
    debug_assert_eq!(target.len(), decoded_len(data.len()));

    let decoded: usize = decode_blocks(base_32, data, target);
    let values: &[u8; 256] = match base_32.alphabet() {
        Alphabet::Standard => &STANDARD_VALUES,
        Alphabet::Hex => &HEX_VALUES,
        Alphabet::Crockford => &CROCKFORD_VALUES,
        Alphabet::ZBase32 => &Z_BASE_32_VALUES,
    };
    decode_rest(
        values,
        &data[decoded..],
        &mut target[decoded_len(decoded)..],
    );
}

/// The values of every char in the standard alphabet, precomputed for the scalar decoding.
static STANDARD_VALUES: [u8; 256] = values(&Base32::STANDARD);

/// The values of every char in the extended hex alphabet, precomputed for the scalar decoding.
static HEX_VALUES: [u8; 256] = values(&Base32::HEX);

/// The values of every char in Crockford's alphabet, precomputed for the scalar decoding.
static CROCKFORD_VALUES: [u8; 256] = values(&Base32::CROCKFORD);

/// The values of every char in the z-base-32 alphabet, precomputed for the scalar decoding.
static Z_BASE_32_VALUES: [u8; 256] = values(&Base32::Z_BASE_32);

/// Gets the values of every char in the alphabet of the `base_32` config.
const fn values(base_32: &Base32) -> [u8; 256] {
    let mut values: [u8; 256] = [0; 256];
    let mut c: usize = 0;
    while c < 256 {
        values[c] = base_32.decode_char(c as u8);
        c += 1;
    }
    values
}

/// Gets the length of the start of the Crockford `data` with whole groups of 8 chars.
///
/// The hyphens are not counted as chars.
pub(crate) fn crockford_decodable_len(data: &[u8]) -> usize {
    let mut rem: usize = (data.len() - count_hyphens(data)) % 8;
    if rem == 0 {
        return data.len();
    }
    for (i, c) in data.iter().enumerate().rev() {
        if *c != CROCKFORD_HYPHEN {
            rem -= 1;
            if rem == 0 {
                return i;
            }
        }
    }
    0
}

/// Counts the Crockford hyphens of the `data`.
///
/// # Note
/// - Each chunk is counted in a `u8`, which can't overflow.
/// - So the count is vectorized in byte lanes.
#[inline(always)]
pub(crate) fn count_hyphens(data: &[u8]) -> usize {
    data.chunks(255)
        .map(|chunk| {
            chunk
                .iter()
                .fold(0u8, |n, c| n + (*c == CROCKFORD_HYPHEN) as u8) as usize
        })
        .sum()
}

/// Decodes the Crockford `data` into the `target` without its hyphens.
///
/// The chars are decoded a chunk at a time.
///
/// # Note
/// - The `data` must be unpadded.
/// - The `data` length without the hyphens must not be 1, 3 or 6 more than a multiple of 8.
/// - The `target` length must be exactly the decoded length of the `data` without the hyphens.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline(never)]
pub(crate) fn decode_without_hyphens(
    base_32: &Base32,
    data: &[u8],
    target: &mut [MaybeUninit<u8>],
) {
    // The chunk is a multiple of 8 chars, so every chunk but the last decodes as whole groups.
    let mut chunk: [u8; 256] = [0; 256];
    let mut len: usize = 0;
    let mut decoded: usize = 0;
    for c in data {
        // Every char is written, but only the chars other than hyphens are kept.
        // So there is no branch per char.
        chunk[len % 256] = *c;
        len += (*c != CROCKFORD_HYPHEN) as usize;
        if len == chunk.len() {
            decode(base_32, &chunk, &mut target[decoded..decoded + 160]);
            (len, decoded) = (0, decoded + 160);
        }
    }
    decode(base_32, &chunk[..len], &mut target[decoded..]);
}

/// Decodes the `rest` of the data into the `target` with the char `values`.
///
/// The chars are decoded one group at a time.
///
/// # Note
/// - The `rest` must be unpadded.
#[inline(always)]
fn decode_rest(values: &[u8; 256], rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (groups, last): (&[[u8; 8]], &[u8]) = rest.as_chunks::<8>();
    let (group_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(groups.len() * 5);
    for (group, target) in groups.iter().zip(group_targets.as_chunks_mut::<5>().0) {
        *target = decode_group(group.map(|c| values[c as usize])).map(MaybeUninit::new);
    }
    if last.is_empty() {
        return;
    }

    // The missing chars are filled with the value `0`, which doesn't change the decoded bytes.
    let mut group: [u8; 8] = [0; 8];
    for (value, c) in group.iter_mut().zip(last) {
        *value = values[*c as usize];
    }
    for (target, b) in last_target.iter_mut().zip(decode_group(group)) {
        target.write(b);
    }
}

/// Decodes the 8 5-bit `values` of a group as 5 bytes.
#[inline(always)]
fn decode_group(values: [u8; 8]) -> [u8; 5] {
    let bits: u64 = values
        .iter()
        .fold(0, |bits, value| (bits << 5) | *value as u64);
    let [_, _, _, a, b, c, d, e]: [u8; 8] = bits.to_be_bytes();
    [a, b, c, d, e]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The configs to test, with every alphabet and both cases.
    const CONFIGS: [Base32; 5] = [
        Base32::STANDARD,
        Base32::HEX,
        Base32::CROCKFORD,
        Base32::Z_BASE_32,
        Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid"),
    ];

    /// Decodes unpadded data as a vec.
    fn decoded(base_32: &Base32, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(data.len())];
        decode(base_32, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Decodes unpadded data as a vec one group at a time.
    fn expected(base_32: &Base32, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(data.len())];
        decode_rest(&values(base_32), data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    #[test]
    fn maps_each_char_to_its_value() {
        let test_cases: [(Base32, &[u8; 256]); 4] = [
            (Base32::STANDARD, &STANDARD_VALUES),
            (Base32::HEX, &HEX_VALUES),
            (Base32::CROCKFORD, &CROCKFORD_VALUES),
            (Base32::Z_BASE_32, &Z_BASE_32_VALUES),
        ];
        for (base_32, values) in test_cases {
            for c in 0u8..=255 {
                let value: u8 = base_32.decode_char(c);
                assert_eq!(values[c as usize], value, "base_32={base_32:?} c={c:#04X}");
            }
        }
    }

    #[test]
    fn decodes_the_crockford_aliases() {
        let test_cases: &[(u8, u8)] = &[
            (b'I', 1),
            (b'i', 1),
            (b'L', 1),
            (b'l', 1),
            (b'O', 0),
            (b'o', 0),
        ];
        for (c, expected) in test_cases {
            let value: u8 = Base32::CROCKFORD.decode_char(*c);
            assert_eq!(value, *expected, "c={c:#04X}");
        }
    }

    #[test]
    fn counts_the_hyphens() {
        // Lengths around the chunks, with a hyphen at every 3rd byte.
        for len in [0usize, 1, 254, 255, 256, 509, 510, 511, 1000] {
            let data: Vec<u8> = (0..len)
                .map(|i: usize| if i.is_multiple_of(3) { b'-' } else { b'0' })
                .collect();
            assert_eq!(count_hyphens(&data), len.div_ceil(3), "len={len}");
        }
    }

    #[test]
    fn gets_the_decodable_len_of_crockford_data() {
        let test_cases: &[(&[u8], usize)] = &[
            (b"", 0),
            (b"---", 3),
            (b"---ABC", 3),
            (b"---A-B-C-", 3),
            (b"12345678", 8),
            (b"12345678--", 10),
            (b"12345678--AB-", 10),
            (b"-1-2-3-4-5-6-7-8--9-", 18),
        ];
        for (data, expected) in test_cases {
            assert_eq!(crockford_decodable_len(data), *expected, "data={data:?}");
        }
    }

    #[test]
    fn gets_the_decodable_len_of_each_prefix() {
        // Check every prefix of a hyphenated string against a direct forward scan.
        let sample: &[u8] = b"--01-23-4567--89-AB-CD-EF-GH-JK--MNPQ-RSTV-WXYZ--";
        for len in 0..=sample.len() {
            let data: &[u8] = &sample[..len];
            let expected: usize = forward_decodable_len(data);
            assert_eq!(crockford_decodable_len(data), expected, "data={data:?}");
        }
    }

    /// Gets the length of the start of Crockford data with whole groups of 8 chars.
    ///
    /// # Note
    /// - The `data` is scanned forward, one char at a time.
    fn forward_decodable_len(data: &[u8]) -> usize {
        let mut chars: usize = 0;
        let mut expected: usize = 0;
        for (i, c) in data.iter().enumerate() {
            if *c != b'-' {
                chars += 1;
            }
            if chars.is_multiple_of(8) {
                expected = i + 1;
            }
        }
        expected
    }

    #[test]
    fn decodes_without_the_hyphens() {
        let data: Vec<u8> = (0..1000).map(|i: usize| (i * 7) as u8).collect();
        let mut encoded: Vec<u8> = vec![0; Base32::CROCKFORD.encoded_len(&data)];
        Base32::CROCKFORD
            .encode_to_slice(&data, &mut encoded)
            .expect("the target has room");
        // Hyphens every few chars and runs of hyphens.
        // So the chunks split the groups at many positions.
        for every in [1, 3, 8, 255, 256, 257] {
            for len in [0, 2, 8, 255, 256, 258, 300, 517, encoded.len()] {
                let chars: &[u8] = &encoded[..len];
                let hyphenated: Vec<u8> = hyphenated(chars, every);
                assert_eq!(
                    decoded_without_hyphens(&hyphenated, chars.len()),
                    expected(&Base32::CROCKFORD, chars),
                    "every={every} len={len}"
                );
            }
        }
    }

    /// Decodes unpadded Crockford data without its hyphens as a vec.
    ///
    /// # Note
    /// - The `data` must have `chars` chars without its hyphens.
    fn decoded_without_hyphens(data: &[u8], chars: usize) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); decoded_len(chars)];
        decode_without_hyphens(&Base32::CROCKFORD, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Copies the chars with hyphens added.
    ///
    /// # Note
    /// - There are 1 or 2 hyphens before each run of `every` chars.
    /// - A hyphen is also added at the end.
    fn hyphenated(chars: &[u8], every: usize) -> Vec<u8> {
        let mut hyphenated: Vec<u8> = Vec::default();
        for (i, c) in chars.iter().enumerate() {
            if i % every == 0 {
                hyphenated.extend_from_slice(if i % 2 == 0 { b"-" } else { b"--" });
            }
            hyphenated.push(*c);
        }
        hyphenated.push(b'-');
        hyphenated
    }

    #[test]
    fn decodes_each_char_in_either_case() {
        for base_32 in CONFIGS {
            for (value, c) in base_32.chars().iter().enumerate() {
                for c in [c.to_ascii_uppercase(), c.to_ascii_lowercase()] {
                    assert_eq!(
                        base_32.decode_char(c),
                        value as u8,
                        "base_32={base_32:?} c={c:#04X}"
                    );
                }
            }
        }
    }

    #[test]
    fn decodes_like_the_scalar_decoding() {
        // Every byte value is in the data.
        // So the SIMD decoding must match the scalar one for invalid data too.
        let random: Vec<u8> = random_bytes();
        for base_32 in CONFIGS {
            let mut valid: Vec<u8> = vec![0; base_32.encoded_len(&random)];
            base_32
                .encode_to_slice(&random, &mut valid)
                .expect("the target has room");
            assert_decodes(&base_32, &random);
            assert_decodes(&base_32, &valid);
        }
    }

    /// Asserts that a config decodes the data like the scalar decoding.
    ///
    /// # Note
    /// - Every valid length up to a few blocks is decoded, with every tail length.
    /// - The longer loops of the SSSE3 kernel only run on a CPU without AVX2.
    fn assert_decodes(base_32: &Base32, data: &[u8]) {
        for len in (0..=200).filter(|len: &usize| !matches!(len % 8, 1 | 3 | 6)) {
            for start in [0, 1, 7] {
                let data: &[u8] = &data[start..start + len];
                assert_eq!(
                    decoded(base_32, data),
                    expected(base_32, data),
                    "base_32={base_32:?} data={data:?}"
                );
            }
        }
        let data: &[u8] = &data[..data.len() / 8 * 8];
        assert_eq!(
            decoded(base_32, data),
            expected(base_32, data),
            "base_32={base_32:?}"
        );
    }

    /// Creates pseudo-random bytes and then every byte value.
    fn random_bytes() -> Vec<u8> {
        let mut seed: u32 = 1;
        (0..1024)
            .map(|_: usize| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .chain(0..=255)
            .collect()
    }

    #[test]
    fn counts_a_long_run_of_hyphens() {
        for len in [254, 255, 256, 257, 511, 1000] {
            assert_eq!(count_hyphens(&vec![b'-'; len]), len, "len={len}");
        }
    }
}
