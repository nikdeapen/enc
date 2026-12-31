use crate::base_85::Variant;
use crate::base_85::ascii85::{Frame, Visitor, split_frame, walk};
use crate::base_85::simd::{MIN_GROUPS_LEN, decode_digit_groups, decode_groups};
use core::mem::MaybeUninit;

/// A visitor that decodes the parts of an Ascii85 body.
struct Ascii85Decoder<'a> {
    target: &'a mut [MaybeUninit<u8>],

    /// The length of the data decoded so far.
    len: usize,
}

impl Ascii85Decoder<'_> {
    //! Writing

    /// Writes the 4 bytes of a block at the end of the decoded data.
    ///
    /// # Note
    /// - It's `None` if the `target` is too short.
    #[inline(always)]
    fn write(&mut self, bytes: [u8; 4]) -> Option<()> {
        *self.target.get_mut(self.len..)?.first_chunk_mut::<4>()? = bytes.map(MaybeUninit::new);
        self.len += 4;
        Some(())
    }
}

impl Visitor for Ascii85Decoder<'_> {
    fn group(&mut self, _index: usize, digits: [u8; 5]) -> Option<()> {
        self.write(group_value(digits).to_be_bytes())
    }

    fn zeros(&mut self, _index: usize) -> Option<()> {
        self.write([0; 4])
    }

    fn whitespace(&mut self, _index: usize) -> Option<()> {
        Some(())
    }

    fn groups(&mut self, _index: usize, rest: &[u8]) -> Option<usize> {
        let target: &mut [MaybeUninit<u8>] = self.target.get_mut(self.len..)?;
        let decoded: usize = decode_digit_groups(Variant::Ascii85.values(), rest, target);
        self.len += decoded / 5 * 4;
        Some(decoded)
    }

    fn last(&mut self, _index: usize, digits: [u8; 5], len: usize) -> Option<()> {
        // A single char holds no whole byte. So it decodes to nothing.
        let bytes: usize = len - 1;
        write_last(
            digits,
            len,
            self.target.get_mut(self.len..self.len + bytes)?,
        );
        self.len += bytes;
        Some(())
    }
}

/// Gets the length of `len` chars decoded with a short last group as 1 less byte than its chars.
///
/// # Note
/// - A last group of 1 char is invalid and counts as 0 bytes.
#[inline(always)]
pub(super) const fn compact_decoded_len(len: usize) -> usize {
    len / 5 * 4 + (len % 5).saturating_sub(1)
}

/// Decodes Z85 or Git data.
///
/// # Note
/// - The `data` length must not be 1 more than a multiple of 5.
/// - The `target` length must be exactly the [compact_decoded_len] of the `data`.
/// - The `target` can start uninitialized. Every byte of it is written.
/// - Invalid data decodes to unspecified bytes. A group above `u32::MAX` wraps.
#[inline]
pub(super) fn decode(values: &[u8; 256], data: &[u8], target: &mut [MaybeUninit<u8>]) {
    debug_assert!(data.len() % 5 != 1);
    debug_assert_eq!(target.len(), compact_decoded_len(data.len()));

    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if data.len() < MIN_GROUPS_LEN {
        decode_scalar(values, data, target);
    } else {
        decode_simd(values, data, target);
    }
}

/// Decodes the start of the data with SIMD and the rest of it one group at a time.
#[inline(never)]
fn decode_simd(values: &[u8; 256], data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let decoded: usize = decode_groups(values, data, target);
    // SAFETY: The decoded groups are in the `data`. Their bytes are in the `target`.
    let (data, target): (&[u8], &mut [MaybeUninit<u8>]) = unsafe {
        (
            data.get_unchecked(decoded..),
            target.get_unchecked_mut(decoded / 5 * 4..),
        )
    };
    decode_scalar(values, data, target);
}

/// Decodes the data one group at a time.
#[inline(always)]
fn decode_scalar(values: &[u8; 256], data: &[u8], target: &mut [MaybeUninit<u8>]) {
    let (groups, last): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    let (group_targets, last_target): (&mut [MaybeUninit<u8>], &mut [MaybeUninit<u8>]) =
        target.split_at_mut(groups.len() * 4);
    for (group, target) in groups.iter().zip(group_targets.as_chunks_mut::<4>().0) {
        let value: u32 = group_value(group.map(|c: u8| values[c as usize]));
        *target = value.to_be_bytes().map(MaybeUninit::new);
    }
    if !last.is_empty() {
        write_last(last_digits(values, last), last.len(), last_target);
    }
}

/// Gets the digits of the chars of a short last group.
#[inline(always)]
pub(super) fn last_digits(values: &[u8; 256], last: &[u8]) -> [u8; 5] {
    let mut digits: [u8; 5] = [0; 5];
    for (digit, c) in digits.iter_mut().zip(last) {
        *digit = values[*c as usize];
    }
    digits
}

/// Writes the bytes of a short last group.
///
/// # Note
/// - The group is the first `len` of the `digits`.
/// - The `target` must be exactly as long as the bytes.
#[inline(always)]
fn write_last(digits: [u8; 5], len: usize, target: &mut [MaybeUninit<u8>]) {
    let bytes: [u8; 4] = last_value(digits, len).to_be_bytes();
    for (target, b) in target.iter_mut().zip(bytes) {
        target.write(b);
    }
}

/// Gets the value of the 5 digits of a group.
///
/// # Note
/// - It wraps above `u32::MAX`.
#[inline(always)]
pub(super) fn group_value(digits: [u8; 5]) -> u32 {
    let [a, b, c, d, e]: [u32; 5] = digits.map(u32::from);
    // The digits are multiplied by their powers apart. So the products run in parallel.
    a.wrapping_mul(52_200_625)
        .wrapping_add(b * 614_125 + c * 7225 + d * 85 + e)
}

/// Gets the value of a short last group.
///
/// # Note
/// - The group is the first `len` of the `digits`. It is padded with the highest digit.
/// - The padding rounds up. So the first `len - 1` bytes of the value are the bytes that encode to
///   the digits.
#[inline(always)]
pub(super) fn last_value(digits: [u8; 5], len: usize) -> u32 {
    group_value(padded_last(digits, len))
}

/// Pads the digits of a short last group with the highest digit.
///
/// # Note
/// - The group is the first `len` of the `digits`.
#[inline(always)]
pub(super) fn padded_last(digits: [u8; 5], len: usize) -> [u8; 5] {
    let mut digits: [u8; 5] = digits;
    digits[len..].fill(84);
    digits
}

/// Gets an upper bound of the length of the decoded Ascii85 data.
///
/// # Note
/// - A `z` decodes to 4 bytes. The other chars decode to at most 4 bytes per 5 chars.
/// - So the bound counts the `z` chars.
/// - It's `usize::MAX` if the bound overflows.
#[inline]
pub(super) fn max_ascii85_len(data: &[u8]) -> usize {
    let (body, _): (&[u8], Frame) = split_frame(data);
    let zeros: usize = body.iter().filter(|c: &&u8| **c == b'z').count();
    let others: usize = body.len() - zeros;
    zeros
        .saturating_mul(4)
        .saturating_add(compact_decoded_len(others))
}

/// Decodes Ascii85 data and gets the decoded length.
///
/// # Note
/// - Invalid data decodes to unspecified bytes. A group above `u32::MAX` wraps.
/// - It's `None` if the `target` is too short.
/// - A `target` that is too short can be partly written.
#[inline]
pub(super) fn decode_ascii85(data: &[u8], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
    let (body, _): (&[u8], Frame) = split_frame(data);
    let mut decoder: Ascii85Decoder = Ascii85Decoder { target, len: 0 };
    walk(body, &mut decoder)?;
    Some(decoder.len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base_85::encode::{encode, encode_ascii85};
    use crate::base_85::{Scalar, edited_bodies};

    /// Decodes an Ascii85 body.
    ///
    /// # Note
    /// - It decodes one group at a time if `scalar`.
    /// - It's `None` if the decoder stops the walk.
    fn decoded_body(body: &[u8], scalar: bool) -> Option<Vec<u8>> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); body.len() * 4];
        let mut decoder: Ascii85Decoder = Ascii85Decoder {
            target: &mut target,
            len: 0,
        };
        walk_body(body, &mut decoder, scalar)?;
        let len: usize = decoder.len;
        // SAFETY: The first `len` bytes were initialized by the walk.
        Some(
            target[..len]
                .iter()
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect(),
        )
    }

    /// Walks an Ascii85 body with a decoder.
    ///
    /// # Note
    /// - It walks one group at a time if `scalar`.
    /// - It's `None` if the `decoder` stops the walk.
    fn walk_body(body: &[u8], decoder: &mut Ascii85Decoder, scalar: bool) -> Option<()> {
        if scalar {
            walk(body, &mut Scalar { visitor: decoder })
        } else {
            walk(body, decoder)
        }
    }

    #[test]
    fn decodes_ascii85_with_simd_like_one_group_at_a_time() {
        for body in edited_bodies() {
            assert_eq!(
                decoded_body(&body, false),
                decoded_body(&body, true),
                "body={body:?}"
            );
        }
    }

    /// Creates `len` pseudo-random bytes and then every byte value.
    fn random(len: usize) -> Vec<u8> {
        let mut seed: u32 = 1;
        (0..len)
            .map(|_: usize| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .chain(0..=255)
            .collect()
    }

    /// Decodes the data one group at a time with `u64` math.
    fn expected(values: &[u8; 256], data: &[u8]) -> Vec<u8> {
        let mut expected: Vec<u8> = Vec::default();
        for group in data.chunks(5) {
            let value: u64 = (0..5).fold(0, |value: u64, i: usize| {
                value * 85 + group.get(i).map_or(84, |c: &u8| values[*c as usize] as u64)
            });
            expected.extend_from_slice(&(value as u32).to_be_bytes()[..group.len() - 1]);
        }
        expected
    }

    #[test]
    fn gets_the_value_of_a_full_and_a_short_group() {
        let test_cases: &[([u8; 5], u32)] = &[
            ([0; 5], 0),
            ([0, 0, 0, 0, 84], 84),
            ([0, 0, 0, 1, 0], 85),
            ([1, 0, 0, 0, 0], 52_200_625),
            ([82, 23, 54, 12, 0], u32::MAX),
            ([82, 23, 54, 12, 1], 0),
            ([128; 5], 0x9300_1680),
        ];
        for (digits, expected) in test_cases {
            assert_eq!(group_value(*digits), *expected, "digits={digits:?}");
            assert_eq!(last_value(*digits, 5), *expected, "digits={digits:?}");
        }
        assert_eq!(last_value([0, 1, 0, 0, 0], 2), 1_228_249);
    }

    /// Encodes the data with the chars of a variant.
    ///
    /// # Note
    /// - The `data` must be a whole number of blocks.
    fn encoded(variant: Variant, data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); data.len() / 4 * 5];
        encode(variant.chars(), data, &mut target);
        // SAFETY: Every byte was initialized above.
        target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    /// Checks that [decode] decodes the data like [expected] with the values of a variant.
    fn check_decode(variant: Variant, data: &[u8]) {
        let values: &[u8; 256] = variant.values();
        let mut target: Vec<MaybeUninit<u8>> =
            vec![MaybeUninit::uninit(); compact_decoded_len(data.len())];
        decode(values, data, &mut target);
        // SAFETY: Every byte was initialized above.
        let target: Vec<u8> = target
            .iter()
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect();
        assert_eq!(
            target,
            expected(values, data),
            "variant={variant:?} data={data:?}"
        );
    }

    #[test]
    fn decodes_z85_and_git_data_of_each_len() {
        let random: Vec<u8> = random(1024);
        for variant in [Variant::Z85, Variant::Git] {
            let valid: Vec<u8> = encoded(variant, &random);
            for data in [random.as_slice(), valid.as_slice()] {
                for len in (0..=200).filter(|len: &usize| len % 5 != 1) {
                    check_decode(variant, &data[..len]);
                }
            }
            assert_eq!(
                expected(variant.values(), &valid),
                random[..random.len() / 4 * 4],
                "variant={variant:?}"
            );
        }
    }

    /// Decodes Ascii85 data into a target of `len` bytes.
    ///
    /// # Note
    /// - It's `None` if the target is too short.
    fn decoded_ascii85(data: &[u8], len: usize) -> Option<Vec<u8>> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::new(0xA5); len];
        let decoded: usize = decode_ascii85(data, &mut target)?;
        assert!(
            target[decoded..]
                .iter()
                // SAFETY: Every byte was initialized above.
                .all(|b: &MaybeUninit<u8>| unsafe { b.assume_init() } == 0xA5),
            "data={data:?}"
        );
        Some(
            target[..decoded]
                .iter()
                // SAFETY: Every byte was initialized above.
                .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
                .collect(),
        )
    }

    #[test]
    fn decodes_ascii85_when_the_target_has_room() {
        let test_cases: &[(&[u8], &[u8])] = &[
            (b"<~~>", b""),
            (b"", b""),
            (b"<~z~>", &[0; 4]),
            (b" <~ z!!\n~>\r\n", &[0; 5]),
            (b"87cURD_*#4DfTZ)+T~>", b"Hello, World!"),
            (b"87cUR\nD_*#4\r\nDfTZ)+T", b"Hello, World!"),
            (b"8 7 c U R", b"Hell"),
            (b"<~!~>", b""),
            (b"<~!z!!!!~>", &[0x03, 0x42, 0x00, 0x65]),
        ];
        for (data, expected) in test_cases {
            let max_len: usize = max_ascii85_len(data);
            assert!(max_len >= expected.len(), "data={data:?}");
            for len in [max_len, expected.len()] {
                assert_eq!(
                    decoded_ascii85(data, len).as_deref(),
                    Some(*expected),
                    "data={data:?} len={len}"
                );
            }
            if let Some(len) = expected.len().checked_sub(1) {
                assert_eq!(decoded_ascii85(data, len), None, "data={data:?}");
            }
        }
    }

    /// Encodes the data as Ascii85.
    fn encoded_ascii85(data: &[u8]) -> Vec<u8> {
        let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); data.len() / 4 * 5 + 8];
        let len: usize = encode_ascii85(data, &mut target).expect("the target has room");
        target[..len]
            .iter()
            // SAFETY: Every byte was initialized above.
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    #[test]
    fn round_trips_ascii85_data_of_each_len() {
        let mut data: Vec<u8> = random(256);
        data[8..16].fill(0);
        for len in 0..data.len() {
            let data: &[u8] = &data[..len];
            let encoded: Vec<u8> = encoded_ascii85(data);
            let max_len: usize = max_ascii85_len(&encoded);
            assert_eq!(
                decoded_ascii85(&encoded, max_len).as_deref(),
                Some(data),
                "len={len}"
            );
        }
    }

    #[test]
    fn bounds_the_len_of_any_ascii85_data() {
        // Every short mix of `z`, digits, whitespace and other chars.
        // So the bound holds for invalid data too.
        let chars: &[u8] = b"z!\n~";
        for len in 0..=8u32 {
            for mut index in 0..chars.len().pow(len) {
                let data: Vec<u8> = (0..len)
                    .map(|_: u32| {
                        let c: u8 = chars[index % chars.len()];
                        index /= chars.len();
                        c
                    })
                    .collect();
                let max_len: usize = max_ascii85_len(&data);
                assert!(decoded_ascii85(&data, max_len).is_some(), "data={data:?}");
            }
        }
    }
}
