use crate::base_32::Base32;
use crate::base_32::simd::encode_blocks;
use core::mem::MaybeUninit;

/// Gets the length of `len` bytes encoded without padding, or `usize::MAX` if it overflows.
#[inline(always)]
pub(crate) const fn unpadded_len(len: usize) -> usize {
    (len / 5)
        .saturating_mul(8)
        .saturating_add((len % 5 * 8).div_ceil(5))
}

/// Encodes the `data` into the `target` with the `base_32` config.
///
/// # Note
/// - The `target` length must be exactly the encoded length.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(base_32: &Base32, data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert_eq!(target.len(), base_32.encoded_len(data));

    let (chars_target, padding_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(unpadded_len(data.len()));
    let encoded: usize = encode_blocks(base_32, data, chars_target);
    encode_rest(
        base_32.chars(),
        &data[encoded..],
        &mut chars_target[unpadded_len(encoded)..],
    );
    if let Some(padding) = base_32.padding() {
        encode_padding(padding, padding_target);
    }
}

/// Encodes the `rest` of the data into the `target` with the `chars`, without padding.
///
/// The bytes are encoded one group at a time.
#[inline(always)]
fn encode_rest(chars: &[u8; 32], rest: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (groups, last): (&[[u8; 5]], &[u8]) = rest.as_chunks::<5>();
    let (group_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(groups.len() * 8);
    for (group, target) in groups.iter().zip(group_targets.as_chunks_mut::<8>().0) {
        *target = encode_group(chars, *group).map(MaybeUninit::new);
    }
    encode_last(chars, last, last_target);
}

/// Encodes the `last` bytes, fewer than 5, into the `target` with the `chars`.
#[inline(always)]
fn encode_last(chars: &[u8; 32], last: &[u8], target: &mut [MaybeUninit<u8>]) {
    let group: [u8; 5] = match *last {
        [a] => [a, 0, 0, 0, 0],
        [a, b] => [a, b, 0, 0, 0],
        [a, b, c] => [a, b, c, 0, 0],
        [a, b, c, d] => [a, b, c, d, 0],
        _ => return,
    };
    // The `target` has room for only the chars of the `last` bytes.
    // So the chars of the zeros are not written.
    for (target, c) in target.iter_mut().zip(encode_group(chars, group)) {
        target.write(c);
    }
}

/// Encodes the 5 bytes of the `group` as 8 of the `chars`.
#[inline(always)]
fn encode_group(chars: &[u8; 32], group: [u8; 5]) -> [u8; 8] {
    let [a, b, c, d, e]: [u8; 5] = group;
    let bits: u64 = u64::from_be_bytes([a, b, c, d, e, 0, 0, 0]);
    [59, 54, 49, 44, 39, 34, 29, 24].map(|shift| chars[((bits >> shift) & 0x1F) as usize])
}

/// Writes the `padding` into the `target`, which holds 0, 1, 3, 4 or 6 chars.
#[inline(always)]
fn encode_padding(padding: u8, target: &mut [MaybeUninit<u8>]) {
    // The chars are written as 2 overlapping arrays, since a loop would call `memset`.
    let pads: [MaybeUninit<u8>; 3] = [MaybeUninit::new(padding); 3];
    let len: usize = target.len();
    if len >= 3 {
        target[..3].copy_from_slice(&pads);
        target[len - 3..].copy_from_slice(&pads);
    } else if let [first] = target {
        first.write(padding);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Case;
    use crate::base_32::Alphabet;

    /// Encodes the `data` with the `base_32` config.
    fn encoded(base_32: &Base32, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> =
            vec![MaybeUninit::uninit(); base_32.encoded_len(data)];
        encode(base_32, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Encodes the `data` one group at a time with the `base_32` config.
    fn expected(base_32: &Base32, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> =
            vec![MaybeUninit::uninit(); unpadded_len(data.len())];
        encode_rest(base_32.chars(), data, &mut target);
        // SAFETY: Every byte was initialized above.
        let mut expected: Vec<u8> = target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect();
        if let Some(padding) = base_32.padding() {
            expected.resize(base_32.encoded_len(data), padding);
        }
        expected
    }

    #[test]
    fn encodes_like_the_scalar_encoding() {
        let data: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        let configs: [Base32; 6] = [
            Base32::STANDARD,
            Base32::HEX,
            Base32::CROCKFORD,
            Base32::Z_BASE_32,
            Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid"),
            Base32::new(Alphabet::ZBase32, Case::Upper, Some(b'=')).expect("the config is valid"),
        ];
        for base_32 in configs {
            assert_encodes(&base_32, &data);
        }
    }

    /// Asserts that the `base_32` config encodes the `data` like the scalar encoding.
    ///
    /// Every length up to a few blocks is encoded.
    /// So every SIMD block count and every tail length is encoded.
    fn assert_encodes(base_32: &Base32, data: &[u8]) {
        for len in 0..=150 {
            for start in [0, 1, 7] {
                let data: &[u8] = &data[start..start + len];
                assert_eq!(
                    encoded(base_32, data),
                    expected(base_32, data),
                    "base_32={base_32:?} len={len}"
                );
            }
        }
        assert_eq!(
            encoded(base_32, data),
            expected(base_32, data),
            "base_32={base_32:?}"
        );
    }
}
