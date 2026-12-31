use crate::base_85::Variant;
use crate::base_85::simd::{MIN_BLOCKS_LEN, encode_blocks, encode_nonzero_blocks};
use core::mem::MaybeUninit;

/// The chars that open the frame of Ascii85 data.
pub(crate) const ASCII85_START: [u8; 2] = *b"<~";

/// The chars that close the frame of Ascii85 data.
pub(crate) const ASCII85_END: [u8; 2] = *b"~>";

/// Gets the length of `len` bytes encoded with a short last block as 1 more char than its bytes.
///
/// Returns `usize::MAX` if the length overflows.
#[inline(always)]
pub(crate) const fn compact_encoded_len(len: usize) -> usize {
    (len / 4)
        .saturating_mul(5)
        .saturating_add((len % 4 * 5).div_ceil(4))
}

/// Encodes the `data` into the `target` with the `chars`.
///
/// # Note
/// - The `target` has room for 5 chars per block and 2 to 5 for a short last block.
/// - The short last block is padded with zeros.
/// - Every byte of the `target` is written, so it can start uninitialized.
#[inline]
pub(crate) fn encode(chars: &[u8; 85], data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert!(
        (data.len() + data.len().div_ceil(4)..=data.len().div_ceil(4) * 5).contains(&target.len())
    );

    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if data.len() < MIN_BLOCKS_LEN {
        encode_scalar(chars, data, target);
    } else {
        encode_simd(chars, data, target);
    }
}

/// Encodes the `data` into the `target` with the `chars`.
///
/// The blocks are encoded with SIMD, and then the rest one block at a time.
#[inline(never)]
fn encode_simd(chars: &[u8; 85], data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let encoded: usize = encode_blocks(chars, data, target);
    // SAFETY: The encoded blocks are in the `data`, and their chars are in the `target`.
    let (data, target): (&[u8], &mut [MaybeUninit<u8>]) = unsafe {
        (
            data.get_unchecked(encoded..),
            target.get_unchecked_mut(encoded / 4 * 5..),
        )
    };
    encode_scalar(chars, data, target);
}

/// Encodes the `data` into the `target` with the `chars` one block at a time.
#[inline(always)]
fn encode_scalar(chars: &[u8; 85], data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (blocks, last): (&[[u8; 4]], &[u8]) = data.as_chunks::<4>();
    let (block_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(blocks.len() * 5);
    for (block, target) in blocks.iter().zip(block_targets.as_chunks_mut::<5>().0) {
        *target = encode_block(chars, u32::from_be_bytes(*block)).map(MaybeUninit::new);
    }
    encode_last(chars, last, last_target);
}

/// Encodes the `last` bytes, fewer than 4, into the `target` with the `chars`.
///
/// # Note
/// - The bytes are padded with zeros.
/// - Only the chars the `target` has room for are written.
#[inline(always)]
fn encode_last(chars: &[u8; 85], last: &[u8], target: &mut [MaybeUninit<u8>]) {
    let block: [u8; 4] = match *last {
        [a] => [a, 0, 0, 0],
        [a, b] => [a, b, 0, 0],
        [a, b, c] => [a, b, c, 0],
        _ => return,
    };
    for (target, c) in target
        .iter_mut()
        .zip(encode_block(chars, u32::from_be_bytes(block)))
    {
        target.write(c);
    }
}

/// Encodes the `data` into the `target` as Ascii85, framed by `<~` and `~>`.
///
/// Returns the length of the encoded data, or `None` if the `target` is too short.
///
/// # Note
/// - A block of 4 zero bytes is encoded as `z`.
/// - A short last block is encoded as 1 more char than its bytes.
/// - A `target` that is too short can be partly written.
#[inline]
pub(crate) fn encode_ascii85(data: &[u8], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
    *target.first_chunk_mut::<2>()? = ASCII85_START.map(MaybeUninit::new);
    let (blocks, last): (&[[u8; 4]], &[u8]) = data.as_chunks::<4>();
    let mut len: usize = 2;
    len += encode_ascii85_blocks(blocks, target.get_mut(len..)?)?;
    len += encode_ascii85_end(last, target.get_mut(len..)?)?;
    Some(len)
}

/// Encodes the `blocks` into the `target` as Ascii85 without the frame.
///
/// Returns the length of the encoded blocks, or `None` if the `target` is too short.
///
/// # Note
/// - A block of 4 zero bytes is encoded as `z`.
/// - A `target` that is too short can be partly written.
#[inline]
pub(crate) fn encode_ascii85_blocks(
    blocks: &[[u8; 4]],
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if blocks.as_flattened().len() < MIN_BLOCKS_LEN {
        encode_ascii85_scalar(blocks, target)
    } else {
        encode_ascii85_simd(blocks, target)
    }
}

/// Encodes the `blocks` into the `target` as Ascii85.
///
/// Returns the length of the encoded blocks, or `None` if the `target` is too short.
///
/// # Note
/// - SIMD encodes up to the blocks of zeros, which are encoded one block at a time.
#[inline(never)]
fn encode_ascii85_simd(blocks: &[[u8; 4]], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
    let chars: &[u8; 85] = Variant::Ascii85.chars();
    let mut len: usize = 0;
    let mut rest: &[[u8; 4]] = blocks;
    while rest.as_flattened().len() >= MIN_BLOCKS_LEN {
        let encoded: usize =
            encode_nonzero_blocks(chars, rest.as_flattened(), target.get_mut(len..)?);
        len += encoded / 4 * 5;
        // The next 4 blocks have a block of zeros, or the target is nearly full.
        let (next, after): (&[[u8; 4]], &[[u8; 4]]) =
            rest[encoded / 4..].split_at((rest.len() - encoded / 4).min(4));
        for block in next {
            len += encode_ascii85_block(chars, u32::from_be_bytes(*block), target.get_mut(len..)?)?;
        }
        rest = after;
    }
    len += encode_ascii85_scalar(rest, target.get_mut(len..)?)?;
    Some(len)
}

/// Encodes the `blocks` into the `target` as Ascii85 one block at a time.
///
/// Returns the length of the encoded blocks, or `None` if the `target` is too short.
#[inline(always)]
fn encode_ascii85_scalar(blocks: &[[u8; 4]], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
    let chars: &[u8; 85] = Variant::Ascii85.chars();
    let mut len: usize = 0;
    for block in blocks {
        len += encode_ascii85_block(chars, u32::from_be_bytes(*block), target.get_mut(len..)?)?;
    }
    Some(len)
}

/// Encodes the `last` bytes into the `target` as Ascii85, and then the `~>`.
///
/// Returns the length of the encoded bytes and the `~>`, or `None` if the `target` is too short.
///
/// # Note
/// - The `last` bytes encode as 1 more char than their count.
/// - A `target` that is too short can be partly written.
///
/// # Panics
/// - If there are 4 or more `last` bytes.
#[inline]
pub(crate) fn encode_ascii85_end(last: &[u8], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
    assert!(last.len() < 4, "last length must be less than 4");
    let len: usize = compact_encoded_len(last.len());
    encode_last(Variant::Ascii85.chars(), last, target.get_mut(..len)?);
    *target.get_mut(len..)?.first_chunk_mut::<2>()? = ASCII85_END.map(MaybeUninit::new);
    Some(len + 2)
}

/// Encodes the block `value` into the `target` with the Ascii85 `chars`, as `z` if it is zero.
///
/// Returns the number of chars written, or `None` if the `target` is too short.
#[inline(always)]
fn encode_ascii85_block(
    chars: &[u8; 85],
    value: u32,
    target: &mut [MaybeUninit<u8>],
) -> Option<usize> {
    if value == 0 {
        target.first_mut()?.write(b'z');
        return Some(1);
    }
    *target.first_chunk_mut::<5>()? = encode_block(chars, value).map(MaybeUninit::new);
    Some(5)
}

/// Encodes the block `value` as 5 of the `chars`, from the most significant digit.
#[inline(always)]
fn encode_block(chars: &[u8; 85], value: u32) -> [u8; 5] {
    block_digits(value).map(|digit| {
        debug_assert!(digit < 85);
        // SAFETY: A digit is the high 64 bits of a `u64` times 85, so it is less than 85.
        unsafe { *chars.get_unchecked(digit as usize) }
    })
}

/// The factor that turns a block into a fraction of `85^5` with 64 bits.
///
/// It is `2^64 / 85^5`, rounded up.
const FRACTION: u64 = u64::MAX / 85u64.pow(5) + 1;

/// Gets the 5 digits of the block `value`, from the most significant.
///
/// # Note
/// - Each digit is the integer part of the fraction times 85, which is faster than dividing by 85.
/// - The factor rounds `2^64 / 85^5` up by less than 0.1.
/// - So the error stays under 0.09 of the last digit for any `u32`, and every digit is exact.
#[inline(always)]
pub(crate) fn block_digits(value: u32) -> [u8; 5] {
    // The factor is less than `2^32`, so this cannot overflow.
    let mut fraction: u64 = value as u64 * FRACTION;
    [0; 5].map(|_| {
        let product: u128 = fraction as u128 * 85;
        fraction = product as u64;
        (product >> 64) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes the `data` with the `chars` into a target of the `len`.
    fn encoded(chars: &[u8; 85], data: &[u8], len: usize) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); len];
        encode(chars, data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Encodes the `data` one digit at a time with the `chars`.
    ///
    /// The short last block is padded to 5 chars.
    fn expected(chars: &[u8; 85], data: &[u8]) -> Vec<u8> {
        let mut expected: Vec<u8> = Vec::default();
        for block in data.chunks(4) {
            let mut bytes: [u8; 4] = [0; 4];
            bytes[..block.len()].copy_from_slice(block);
            let value: u32 = u32::from_be_bytes(bytes);
            expected.extend(
                (0..5)
                    .rev()
                    .map(|i: u32| chars[(value / 85u32.pow(i) % 85) as usize]),
            );
        }
        expected
    }

    #[test]
    fn encodes_a_block() {
        let chars: &[u8; 85] = Variant::Ascii85.chars();
        let test_cases: &[(u32, &[u8; 5])] = &[
            (0, b"!!!!!"),
            (1, b"!!!!\""),
            (84, b"!!!!u"),
            (85, b"!!!\"!"),
            (7224, b"!!!uu"),
            (7225, b"!!\"!!"),
            (52_200_625, b"\"!!!!"),
            (u32::MAX, b"s8W-!"),
        ];
        for (value, expected) in test_cases {
            assert_eq!(&encode_block(chars, *value), *expected, "value={value}");
        }
    }

    /// The powers of 85 of the 5 digits of a block, from the least significant.
    const POWERS: [u32; 5] = [1, 85, 7225, 614_125, 52_200_625];

    /// Gets the values around the multiples of each of the `POWERS`, and a spread of the others.
    fn block_values() -> Vec<u32> {
        let multiples: Vec<u32> = POWERS
            .iter()
            .flat_map(|power: &u32| {
                let count: u32 = u32::MAX / power;
                (0..=count)
                    .step_by((count / 4096).max(1) as usize)
                    .map(move |k: u32| k * power)
            })
            .collect();
        multiples
            .iter()
            .flat_map(|value: &u32| [value.saturating_sub(1), *value, value.saturating_add(1)])
            .chain((0..=u32::MAX).step_by(65_537))
            .collect()
    }

    #[test]
    fn splits_a_block_into_its_digits() {
        // The digits were checked for every `u32` once.
        // This checks values around the multiples of each power of 85.
        for value in block_values() {
            let expected: [u8; 5] = POWERS.map(|power: u32| (value / power % 85) as u8);
            let mut digits: [u8; 5] = block_digits(value);
            digits.reverse();
            assert_eq!(digits, expected, "value={value}");
        }
    }

    /// Checks that [encode] encodes the `data` like [expected] with the chars of the `variant`.
    ///
    /// It checks a padded and a compact short last block.
    fn check_encode(variant: Variant, data: &[u8]) {
        let chars: &[u8; 85] = variant.chars();
        let len: usize = data.len();
        let expected: Vec<u8> = expected(chars, data);
        let result: Vec<u8> = encoded(chars, data, expected.len());
        assert_eq!(result, expected, "variant={variant:?} len={len}");
        let compact: usize = compact_encoded_len(len);
        assert_eq!(
            encoded(chars, data, compact),
            expected[..compact],
            "variant={variant:?} len={len}"
        );
    }

    #[test]
    fn encodes_z85_and_git_data_of_each_len() {
        let data: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        for variant in [Variant::Z85, Variant::Git] {
            let chars: &[u8; 85] = variant.chars();
            for len in 0..=200 {
                check_encode(variant, &data[200..200 + len]);
            }
            assert_eq!(
                encoded(chars, &data, data.len() / 4 * 5),
                expected(chars, &data),
                "variant={variant:?}"
            );
        }
    }

    /// Encodes the full blocks of the `data` as Ascii85 one block at a time.
    fn expected_ascii85(data: &[u8]) -> Vec<u8> {
        let chars: &[u8; 85] = Variant::Ascii85.chars();
        let mut expected: Vec<u8> = b"<~".to_vec();
        for block in data.as_chunks::<4>().0 {
            match u32::from_be_bytes(*block) {
                0 => expected.push(b'z'),
                value => expected.extend(encode_block(chars, value)),
            }
        }
        expected.extend(b"~>");
        expected
    }

    #[test]
    fn encodes_an_ascii85_zero_block_at_each_index() {
        let bytes: Vec<u8> = (0..400u32).map(|i: u32| (i * 167 + 13) as u8 | 1).collect();
        for zero in 0..100 {
            let mut data: Vec<u8> = bytes.clone();
            data[zero * 4..zero * 4 + 4].fill(0);
            let expected: Vec<u8> = expected_ascii85(&data);
            let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); expected.len()];
            assert_eq!(
                encode_ascii85(&data, &mut target[..expected.len() - 1]),
                None,
                "zero={zero}"
            );
            assert_eq!(
                encode_ascii85(&data, &mut target),
                Some(expected.len()),
                "zero={zero}"
            );
            // SAFETY: Every byte was initialized above.
            let target: Vec<u8> = target
                .iter()
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect();
            assert_eq!(target, expected, "zero={zero}");
        }
    }

    #[test]
    fn encodes_ascii85_into_each_target_len() {
        let test_cases: &[(&[u8], &[u8])] = &[
            (b"", b"<~~>"),
            (b"\x00", b"<~!!~>"),
            (b"\x00\x00\x00\x00", b"<~z~>"),
            (b"\x00\x00\x00\x00\x00", b"<~z!!~>"),
            (b"\x00\x00\x00\x01\x00\x00\x00\x00", b"<~!!!!\"z~>"),
            (b"Hello, World!", b"<~87cURD_*#4DfTZ)+T~>"),
        ];
        for (data, expected) in test_cases {
            let max_len: usize = compact_encoded_len(data.len()) + 4;
            for len in 0..=max_len {
                check_encode_ascii85(data, expected, len);
            }
        }
    }

    /// Checks that [encode_ascii85] encodes the `data` as the `expected` into `len` bytes.
    ///
    /// A target that is too short fails, and a longer one keeps its other bytes.
    fn check_encode_ascii85(data: &[u8], expected: &[u8], len: usize) {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); len];
        let result: Option<usize> = encode_ascii85(data, &mut target);
        if len < expected.len() {
            assert_eq!(result, None, "data={data:?} len={len}");
            return;
        }
        assert_eq!(result, Some(expected.len()), "data={data:?} len={len}");
        // SAFETY: Every byte was initialized above.
        let target: Vec<u8> = target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect();
        assert_eq!(
            &target[..expected.len()],
            expected,
            "data={data:?} len={len}"
        );
        assert!(
            target[expected.len()..].iter().all(|b: &u8| *b == 0xA5),
            "data={data:?} len={len}"
        );
    }

    #[test]
    fn encodes_blocks_with_values_around_each_power() {
        let data: Vec<u8> = block_values()
            .iter()
            .flat_map(|value: &u32| value.to_be_bytes())
            .collect();
        for variant in [Variant::Z85, Variant::Git] {
            for data in data.chunks(64) {
                check_encode(variant, data);
            }
        }
    }
}
