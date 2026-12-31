use crate::base_64::Base64;
use crate::base_64::simd::encode_blocks;
use core::mem::MaybeUninit;

/// The letters and digits in value order, then placeholders for the 63rd and 64th chars.
pub(crate) static CHARS: [u8; 64] =
    *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789\0\0";

/// The chars of the standard config, so the scalar encoding doesn't build them.
static STANDARD_CHARS: [u8; 64] = Base64::STANDARD.chars();

/// The chars of the URL-safe config, so the scalar encoding doesn't build them.
static URL_SAFE_CHARS: [u8; 64] = Base64::URL_SAFE.chars();

/// Gets the length of `len` bytes encoded without padding, or `usize::MAX` if it overflows.
#[inline(always)]
pub(crate) const fn unpadded_len(len: usize) -> usize {
    (len / 3)
        .saturating_mul(4)
        .saturating_add((len % 3 * 4).div_ceil(3))
}

/// Encodes the `data` into the `target` with the `base_64` config.
///
/// # Note
/// - The `target` length must be exactly the encoded length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(base_64: &Base64, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), base_64.encoded_len(data));

    let (chars_target, padding_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(unpadded_len(data.len()));
    let encoded: usize = encode_blocks(base_64, data, chars_target);
    encode_rest(
        base_64,
        &data[encoded..],
        &mut chars_target[unpadded_len(encoded)..],
    );
    if let Some(padding) = base_64.padding() {
        encode_padding(padding, padding_target);
    }
}

/// Encodes the `rest` of the data into the `target` without padding.
#[inline(always)]
fn encode_rest(base_64: &Base64, rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    if rest.is_empty() {
        return;
    }

    if base_64.is_same_chars_as(&Base64::STANDARD) {
        encode_rest_with(&STANDARD_CHARS, rest, target);
    } else if base_64.is_same_chars_as(&Base64::URL_SAFE) {
        encode_rest_with(&URL_SAFE_CHARS, rest, target);
    } else {
        encode_rest_with(&base_64.chars(), rest, target);
    }
}

/// Encodes the `rest` of the data into the `target` with the `chars`, 2 groups at a time.
#[inline(always)]
fn encode_rest_with(chars: &[u8; 64], rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (pairs, last): (&[[u8; 6]], &[u8]) = rest.as_chunks::<6>();
    let (pair_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(pairs.len() * 8);
    for (pair, target) in pairs.iter().zip(pair_targets.as_chunks_mut::<8>().0) {
        *target = encode_pair(chars, *pair).map(MaybeUninit::new);
    }
    encode_last(chars, last, last_target);
}

/// Encodes the `last` bytes into the `target` with the `chars`.
///
/// # Note
/// - There must be fewer than 6 `last` bytes.
#[inline(always)]
fn encode_last(chars: &[u8; 64], last: &[u8], target: &mut [MaybeUninit<u8>]) {
    let pair: [u8; 6] = match *last {
        [a] => [a, 0, 0, 0, 0, 0],
        [a, b] => [a, b, 0, 0, 0, 0],
        [a, b, c] => [a, b, c, 0, 0, 0],
        [a, b, c, d] => [a, b, c, d, 0, 0],
        [a, b, c, d, e] => [a, b, c, d, e, 0],
        _ => return,
    };
    // The `target` has room for only the chars of the `last` bytes.
    // So the chars of the zeros are not written.
    for (target, c) in target.iter_mut().zip(encode_pair(chars, pair)) {
        target.write(c);
    }
}

/// Encodes the 6 bytes of the `pair` of groups as 8 of the `chars`.
#[inline(always)]
fn encode_pair(chars: &[u8; 64], pair: [u8; 6]) -> [u8; 8] {
    let [a, b, c, d, e, f]: [u8; 6] = pair;
    let bits: u64 = u64::from_be_bytes([a, b, c, d, e, f, 0, 0]);
    [58, 52, 46, 40, 34, 28, 22, 16].map(|shift| chars[((bits >> shift) & 0x3F) as usize])
}

/// Writes the `padding` into the `target`.
///
/// # Note
/// - The `target` must hold at most 2 chars.
#[inline(always)]
fn encode_padding(padding: u8, target: &mut [MaybeUninit<u8>]) {
    // The chars are written one at a time, since a loop would call `memset`.
    match target {
        [first] => {
            first.write(padding);
        }
        [first, second] => {
            first.write(padding);
            second.write(padding);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes the `data` with the `base_64` config.
    fn encoded(base_64: &Base64, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> =
            vec![MaybeUninit::uninit(); base_64.encoded_len(data)];
        encode(base_64, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Encodes the `data` one group at a time with the `base_64` config.
    fn expected(base_64: &Base64, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> =
            vec![MaybeUninit::uninit(); unpadded_len(data.len())];
        encode_rest(base_64, data, &mut target);
        // SAFETY: Every byte was initialized above.
        let mut expected: Vec<u8> = target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect();
        if let Some(padding) = base_64.padding() {
            expected.resize(base_64.encoded_len(data), padding);
        }
        expected
    }

    /// Checks if the `data` encodes the same with SIMD as one group at a time.
    fn assert_encodes_like_groups(base_64: &Base64, data: &[u8]) {
        assert_eq!(
            encoded(base_64, data),
            expected(base_64, data),
            "base_64={base_64:?} data={data:?}"
        );
    }

    #[test]
    fn encodes_data_like_single_groups() {
        let data: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        let test_cases: [Base64; 3] = [
            Base64::STANDARD,
            Base64::URL_SAFE,
            Base64::new(b'!', b'@', Some(b'#')).expect("the config is valid"),
        ];
        for base_64 in test_cases {
            // Every length up to a few blocks, with every tail length.
            // The longer loops of the SSSE3 kernel only run on a CPU without AVX2.
            for len in 0..=150 {
                for start in [0, 1, 7] {
                    assert_encodes_like_groups(&base_64, &data[start..start + len]);
                }
            }
            let data: &[u8] = &data;
            assert_eq!(
                encoded(&base_64, data),
                expected(&base_64, data),
                "base_64={base_64:?}"
            );
        }
    }
}
