use crate::Error;
use crate::base_85::Variant;
use crate::base_85::ascii85::{Frame, Visitor, is_whitespace, split_frame, walk};
use crate::base_85::decode::{last_digits, last_value, padded_last};
use crate::base_85::encode::{ASCII85_END, ASCII85_START, block_digits};
use crate::base_85::simd::{MIN_GROUPS_LEN, valid_digit_groups, valid_groups};
use crate::base_85::variant::INVALID;
use crate::util::{CharName, invalid_at, invalid_char, invalid_with};

/// A visitor that checks if the parts of an Ascii85 body are valid.
///
/// # Note
/// - With `CANONICAL`, it also checks if they are canonical.
/// - With `SIMD`, it checks whole groups with the SIMD validator.
struct Ascii85Validator<const CANONICAL: bool, const SIMD: bool>;

/// A visitor that finds the error of the first invalid part of an Ascii85 body.
///
/// # Note
/// - With `CANONICAL`, a part that isn't canonical is also an error.
struct Ascii85Errors<'a, const CANONICAL: bool> {
    data: &'a [u8],

    /// The offset of the body in the data.
    offset: usize,

    error: Option<Error>,
}

/// Checks if Z85 or Git data is valid.
///
/// # Note
/// - Valid data is chars of the alphabet in groups that fit in 4 bytes.
/// - A short last group must have 2 to 4 chars.
/// - Z85 has no short last group. So the caller must check the length of Z85 data.
#[inline]
pub(super) fn is_valid(values: &[u8; 256], data: &[u8]) -> bool {
    if data.len() % 5 == 1 {
        return false;
    }
    // A call in the path of short data would cost it a stack frame.
    // So the SIMD path is a call of its own.
    if data.len() < MIN_GROUPS_LEN {
        is_valid_scalar(values, data)
    } else {
        is_valid_simd(values, data)
    }
}

/// Checks if the data is valid with SIMD.
///
/// # Note
/// - The rest after the SIMD groups is checked one group at a time.
#[inline(never)]
fn is_valid_simd(values: &[u8; 256], data: &[u8]) -> bool {
    let Some(checked): Option<usize> = valid_groups(values, data) else {
        return false;
    };
    // SAFETY: The checked groups are in the `data`.
    is_valid_scalar(values, unsafe { data.get_unchecked(checked..) })
}

/// Checks if the data is valid one group at a time.
#[inline(always)]
fn is_valid_scalar(values: &[u8; 256], data: &[u8]) -> bool {
    let (groups, last): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    let last_valid: bool = if last.is_empty() {
        true
    } else {
        let digits: [u8; 5] = last_digits(values, last);
        (digits[0] | digits[1] | digits[2] | digits[3]) < INVALID
            && is_last_in_range(digits, last.len())
    };
    last_valid
        && groups.chunks(32).all(|chunk: &[[u8; 5]]| {
            let mut invalid: u8 = 0;
            for group in chunk {
                let digits: [u8; 5] = group.map(|c: u8| values[c as usize]);
                invalid |= digits[0] | digits[1] | digits[2] | digits[3] | digits[4];
                if !is_in_range(digits) {
                    return false;
                }
            }
            invalid < INVALID
        })
}

/// Checks if the last group of valid Git data is canonical.
///
/// # Note
/// - The full groups are always canonical.
#[inline]
pub(super) fn is_canonical_last_git(data: &[u8]) -> bool {
    let last: &[u8] = data.as_chunks::<5>().1;
    let digits: [u8; 5] = last_digits(Variant::Git.values(), last);
    last.is_empty() || is_canonical_last(digits, last.len())
}

/// Checks if the 5 digits of a group fit in 4 bytes.
///
/// # Note
/// - A digit of 85 or more gives an unspecified result.
#[inline(always)]
fn is_in_range(digits: [u8; 5]) -> bool {
    // The digits below `[82, 23, 54, 12, 0]` are at most `u32::MAX`.
    // So most groups only check the first.
    digits[0] < 82 || wide_value(digits) <= u32::MAX as u64
}

/// Gets the value of the 5 digits of a group.
///
/// # Note
/// - It can be too big for 4 bytes.
#[inline(always)]
fn wide_value(digits: [u8; 5]) -> u64 {
    digits
        .iter()
        .fold(0, |value: u64, digit: &u8| value * 85 + *digit as u64)
}

/// Checks if a short last group has 2 to 4 digits that fit in 4 bytes.
///
/// # Note
/// - The group is the first `len` of the `digits`. They must be less than 85.
#[inline(always)]
fn is_last_in_range(digits: [u8; 5], len: usize) -> bool {
    let digits: [u8; 5] = padded_last(digits, len);
    len >= 2 && is_in_range(digits)
}

/// Checks if the digits of a valid short last group are the digits that encode its bytes.
///
/// # Note
/// - The group is the first `len` of the `digits`.
#[inline(always)]
fn is_canonical_last(digits: [u8; 5], len: usize) -> bool {
    // The bytes are the first `len - 1` bytes of the value. The encoding pads them with zeros.
    let bytes: u32 = last_value(digits, len) & !(u32::MAX >> (8 * (len - 1)));
    block_digits(bytes)[..len] == digits[..len]
}

/// Checks if Ascii85 data is valid.
///
/// # Note
/// - With `CANONICAL`, it also checks if the data is canonical.
#[inline]
pub(super) fn is_valid_ascii85<const CANONICAL: bool>(data: &[u8]) -> bool {
    let (body, frame): (&[u8], Frame) = split_frame(data);
    let frame_ok: bool = match frame {
        Frame::Exact => true,
        Frame::Loose => !CANONICAL,
        Frame::Open => false,
    };
    // A short body skips the SIMD validator.
    // A call to it would cost every walk its registers.
    let valid: Option<()> = if body.len() < MIN_GROUPS_LEN {
        walk(body, &mut Ascii85Validator::<CANONICAL, false>)
    } else {
        walk(body, &mut Ascii85Validator::<CANONICAL, true>)
    };
    frame_ok && valid.is_some()
}

impl<const CANONICAL: bool, const SIMD: bool> Visitor for Ascii85Validator<CANONICAL, SIMD> {
    fn group(&mut self, _index: usize, digits: [u8; 5]) -> Option<()> {
        // The encoding writes a block of zeros as `z`.
        let canonical: bool = !CANONICAL || digits != [0; 5];
        (is_digits(&digits) && is_in_range(digits) && canonical).then_some(())
    }

    fn zeros(&mut self, _index: usize) -> Option<()> {
        Some(())
    }

    fn whitespace(&mut self, _index: usize) -> Option<()> {
        (!CANONICAL).then_some(())
    }

    fn groups(&mut self, _index: usize, rest: &[u8]) -> Option<usize> {
        if SIMD {
            valid_digit_groups::<CANONICAL>(Variant::Ascii85.values(), rest)
        } else {
            Some(0)
        }
    }

    fn last(&mut self, _index: usize, digits: [u8; 5], len: usize) -> Option<()> {
        let valid: bool = is_digits(&digits[..len]) && is_last_in_range(digits, len);
        (valid && (!CANONICAL || is_canonical_last(digits, len))).then_some(())
    }
}

/// Checks if every digit is less than 85.
#[inline(always)]
fn is_digits(digits: &[u8]) -> bool {
    digits.iter().all(|digit: &u8| *digit < 85)
}

/// Creates the error for invalid Z85 or Git data.
///
/// # Note
/// - It names the first problem of the first invalid group.
/// - A short last group gets the `len_error` of the `data` if its length is invalid.
/// - Its chars are checked before its length.
#[cold]
#[inline(never)]
pub(super) fn invalid_error(
    values: &[u8; 256],
    data: &[u8],
    len_error: impl FnOnce() -> Option<Error>,
) -> Error {
    let (groups, last): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    let error: Option<Error> = groups
        .iter()
        .enumerate()
        .find_map(|(i, group): (usize, &[u8; 5])| {
            full_group_error(data, i * 5, group.map(|c: u8| values[c as usize]))
        })
        .or_else(|| {
            let start: usize = data.len() - last.len();
            let digits: [u8; 5] = last_digits(values, last);
            last_group_error(data, start, digits, last.len(), len_error)
        });
    debug_assert!(error.is_some(), "valid data has no error");
    error.unwrap_or_else(Error::invalid_encoded_data)
}

/// Creates the error for a full group of Z85 or Git data.
///
/// # Note
/// - The `start` is the index of its first char in the `data`.
/// - It's `None` unless the group has an invalid char or is too big.
fn full_group_error(data: &[u8], start: usize, digits: [u8; 5]) -> Option<Error> {
    match digits.iter().position(|digit: &u8| *digit == INVALID) {
        Some(i) => Some(invalid_char(data, start + i)),
        None => (!is_in_range(digits)).then(|| group_error(start, digits)),
    }
}

/// Creates the error for a short last group of Z85 or Git data.
///
/// # Note
/// - The group is the first `len` of the `digits`.
/// - The `start` is the index of its first char in the `data`.
/// - It's `None` unless the group has an invalid char, the `len_error` or is too big.
fn last_group_error(
    data: &[u8],
    start: usize,
    digits: [u8; 5],
    len: usize,
    len_error: impl FnOnce() -> Option<Error>,
) -> Option<Error> {
    match digits[..len]
        .iter()
        .position(|digit: &u8| *digit == INVALID)
    {
        Some(i) => Some(invalid_char(data, start + i)),
        None => len_error().or_else(|| {
            (len != 0 && !is_last_in_range(digits, len)).then(|| last_error(start, digits, len))
        }),
    }
}

/// Creates the error for invalid Ascii85 data.
///
/// # Note
/// - It names the first problem of the body or else of the frame.
#[cold]
#[inline(never)]
pub(super) fn invalid_ascii85_error(data: &[u8]) -> Error {
    let (body, frame): (&[u8], Frame) = split_frame(data);
    let (offset, has_start): (usize, bool) = body_offset(data, body);
    let end: Option<usize> = body.windows(2).position(|pair: &[u8]| *pair == ASCII85_END);
    let (body, early_end): (&[u8], bool) = match (has_start, end) {
        (true, Some(end)) => (&body[..end], true),
        _ => (body, false),
    };
    let error: Option<Error> = ascii85_body_error::<false>(data, body, offset).or_else(|| {
        (frame == Frame::Open || early_end)
            .then(|| open_frame_error(data, offset, offset + body.len()))
    });
    debug_assert!(error.is_some(), "valid data has no error");
    error.unwrap_or_else(Error::invalid_encoded_data)
}

/// Creates the error for valid Git data that isn't canonical.
///
/// # Note
/// - It names the short last group.
#[cold]
#[inline(never)]
pub(super) fn non_canonical_git_error(data: &[u8]) -> Error {
    debug_assert!(!is_canonical_last_git(data));
    non_canonical_last_error(data.len() - data.as_chunks::<5>().1.len())
}

/// Creates the error for valid Ascii85 data that isn't canonical.
///
/// # Note
/// - It names the first problem of the frame or body.
#[cold]
#[inline(never)]
pub(super) fn non_canonical_ascii85_error(data: &[u8]) -> Error {
    let (body, _): (&[u8], Frame) = split_frame(data);
    let (offset, has_start): (usize, bool) = body_offset(data, body);
    let error: Option<Error> = if !has_start {
        Some(invalid_at(
            None,
            "not canonical: the data does not start with \"<~\"",
        ))
    } else if data.first().is_some_and(|c: &u8| is_whitespace(*c)) {
        Some(outside_frame_error(data, 0))
    } else {
        ascii85_body_error::<true>(data, body, offset).or_else(|| {
            let after: usize = offset + body.len() + ASCII85_END.len();
            (after < data.len()).then(|| outside_frame_error(data, after))
        })
    };
    debug_assert!(error.is_some(), "canonical data has no error");
    error.unwrap_or_else(Error::invalid_encoded_data)
}

/// Gets the offset of an Ascii85 body in the data and if a `<~` is right before it.
fn body_offset(data: &[u8], body: &[u8]) -> (usize, bool) {
    let offset: usize = body.as_ptr().addr() - data.as_ptr().addr();
    let has_start: bool = offset >= ASCII85_START.len()
        && data[offset - ASCII85_START.len()..offset] == ASCII85_START;
    (offset, has_start)
}

/// Creates the error for whitespace outside the frame of valid Ascii85 data.
fn outside_frame_error(data: &[u8], index: usize) -> Error {
    let c: u8 = data[index];
    invalid_with(
        Some(index),
        "not canonical: whitespace outside the frame",
        format_args!("not canonical: {} is outside the frame", CharName { c }),
    )
}

/// Creates the error for an Ascii85 body.
///
/// # Note
/// - The `body` is at the `offset` of the `data`.
/// - It's `None` if the `body` is valid. With `CANONICAL`, it's `None` if the `body` is canonical.
fn ascii85_body_error<const CANONICAL: bool>(
    data: &[u8],
    body: &[u8],
    offset: usize,
) -> Option<Error> {
    let mut errors: Ascii85Errors<CANONICAL> = Ascii85Errors {
        data,
        offset,
        error: None,
    };
    walk(body, &mut errors);
    errors.error
}

/// Creates the error for Ascii85 data that doesn't end with its first `~>`.
///
/// # Note
/// - The `data` has a `<~` before the `offset` of its body.
/// - The body ends at the `end`. That is the first `~>` if the `data` has one before more chars.
fn open_frame_error(data: &[u8], offset: usize, end: usize) -> Error {
    let after: Option<usize> = data[end..]
        .iter()
        .skip(ASCII85_END.len())
        .position(|c: &u8| !is_whitespace(*c));
    match (data[end..].starts_with(&ASCII85_END), after) {
        (true, Some(i)) => after_end_error(data, end, end + ASCII85_END.len() + i),
        _ => {
            let start: usize = offset - ASCII85_START.len();
            invalid_at(Some(start), "the \"<~\" has no \"~>\" at the end")
        }
    }
}

/// Creates the error for the char at the `index` of the Ascii85 `data`.
///
/// The char is after the `~>` at the `end`.
fn after_end_error(data: &[u8], end: usize, index: usize) -> Error {
    let c: u8 = data[index];
    invalid_with(
        Some(index),
        "char after the \"~>\"",
        format_args!("the {} is after the \"~>\" at index {end}", CharName { c }),
    )
}

impl<const CANONICAL: bool> Ascii85Errors<'_, CANONICAL> {
    //! Errors

    /// Stops the walk with an error.
    fn stop(&mut self, error: Error) -> Option<()> {
        self.error = Some(error);
        None
    }

    /// Creates the error for the first char of a group that is not whitespace or a digit.
    ///
    /// # Note
    /// - The group starts at the `index`.
    /// - A `z` is only a block of zeros at the start of a group.
    /// - So it has its own error inside a group.
    fn invalid_char_error(&self, index: usize) -> Error {
        let is_invalid = |c: &u8| !is_whitespace(*c) && c.wrapping_sub(b'!') >= 85;
        let skipped: Option<usize> = self.data[index..].iter().position(is_invalid);
        let index: usize = index + skipped.unwrap_or(0);
        if self.data[index] == b'z' {
            invalid_at(Some(index), "the 'z' is inside a group")
        } else {
            invalid_char(self.data, index)
        }
    }
}

impl<const CANONICAL: bool> Visitor for Ascii85Errors<'_, CANONICAL> {
    fn group(&mut self, index: usize, digits: [u8; 5]) -> Option<()> {
        let index: usize = self.offset + index;
        if !is_digits(&digits) {
            self.stop(self.invalid_char_error(index))
        } else if !is_in_range(digits) {
            self.stop(group_error(index, digits))
        } else if CANONICAL && digits == [0; 5] {
            let message: &str = "not canonical: group is 4 zero bytes, which encode as 'z'";
            self.stop(invalid_at(Some(index), message))
        } else {
            Some(())
        }
    }

    fn zeros(&mut self, _index: usize) -> Option<()> {
        Some(())
    }

    fn whitespace(&mut self, index: usize) -> Option<()> {
        if CANONICAL {
            let index: usize = self.offset + index;
            let c: u8 = self.data[index];
            self.stop(invalid_with(
                Some(index),
                "not canonical: whitespace",
                format_args!("not canonical: {} is whitespace", CharName { c }),
            ))
        } else {
            Some(())
        }
    }

    fn last(&mut self, index: usize, digits: [u8; 5], len: usize) -> Option<()> {
        let index: usize = self.offset + index;
        if !is_digits(&digits[..len]) {
            self.stop(self.invalid_char_error(index))
        } else if !is_last_in_range(digits, len) {
            self.stop(last_error(index, digits, len))
        } else if CANONICAL && !is_canonical_last(digits, len) {
            self.stop(non_canonical_last_error(index))
        } else {
            Some(())
        }
    }
}

/// Creates the error for an invalid short last group.
///
/// # Note
/// - The group is the first `len` of the `digits`.
/// - The group must have 1 char or be too big for its bytes.
fn last_error(index: usize, digits: [u8; 5], len: usize) -> Error {
    debug_assert!(len == 1 || !is_last_in_range(digits, len));

    match len {
        1 => invalid_at(Some(index), "last group has only 1 char"),
        2 => invalid_at(Some(index), "last group is too big for 1 byte"),
        _ => invalid_with(
            Some(index),
            "last group is too big for its bytes",
            format_args!("last group is too big for {} bytes", len - 1),
        ),
    }
}

/// Creates the error for a valid short last group that isn't the encoding of its bytes.
fn non_canonical_last_error(index: usize) -> Error {
    let message: &str = "not canonical: last group is not the encoding of its bytes";
    invalid_at(Some(index), message)
}

/// Creates the error for a group that is too big for 4 bytes.
fn group_error(index: usize, digits: [u8; 5]) -> Error {
    invalid_with(
        Some(index),
        "group is too big",
        format_args!("group is too big: {} > {}", wide_value(digits), u32::MAX),
    )
}

#[cfg(test)]
mod tests {
    use crate::base_85::Variant;
    use crate::base_85::ascii85::{Scalar, edited_bodies, walk};
    use crate::base_85::decode::last_digits;
    use crate::base_85::encode::encode;
    use crate::base_85::validate::{
        Ascii85Validator, is_canonical_last, is_canonical_last_git, is_in_range, is_last_in_range,
        is_valid, is_valid_ascii85, wide_value,
    };
    use crate::base_85::variant::INVALID;
    use core::mem::MaybeUninit;

    /// Checks if the Z85 or Git `data` is valid with the char `values`, one group at a time.
    fn expected_is_valid(values: &[u8; 256], data: &[u8]) -> bool {
        let (groups, last): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
        data.iter().all(|c| values[*c as usize] != INVALID)
            && groups
                .iter()
                .all(|group| is_in_range(group.map(|c| values[c as usize])))
            && (last.is_empty() || is_last_in_range(last_digits(values, last), last.len()))
    }

    #[test]
    fn fn_is_in_range() {
        for first in 0..85 {
            for digits in [
                [first, 0, 0, 0, 0],
                [first, 84, 84, 84, 84],
                [first, 23, 54, 12, 0],
                [first, 23, 54, 12, 1],
            ] {
                assert_eq!(
                    is_in_range(digits),
                    wide_value(digits) <= u32::MAX as u64,
                    "digits={digits:?}"
                );
            }
        }
    }

    #[test]
    fn fn_is_canonical_last() {
        // Every short last group of 2 or 3 digits.
        // Only the encodings of the bytes are canonical.
        for len in 2..=3 {
            let mut canonical: usize = 0;
            for index in 0..85usize.pow(len as u32) {
                let mut digits: [u8; 5] = [0; 5];
                for (i, digit) in digits[..len].iter_mut().enumerate() {
                    *digit = (index / 85usize.pow(i as u32) % 85) as u8;
                }
                canonical += is_canonical_last(digits, len) as usize;
            }
            assert_eq!(canonical, 1 << (8 * (len - 1)), "len={len}");
        }
    }

    #[test]
    fn fn_is_valid() {
        let test_cases: &[(Variant, &[u8], bool)] = &[
            (Variant::Z85, b"", true),
            (Variant::Z85, b"HelloWorld", true),
            (Variant::Z85, b"%nSc0", true),
            (Variant::Z85, b"%nSc1", false),
            (Variant::Z85, b"#####", false),
            (Variant::Z85, b"Hell\"", false),
            (Variant::Git, b"01", true),
            (Variant::Git, b"|NsC0|Ns9", true),
            (Variant::Git, b"|NsC0|Nj", true),
            (Variant::Git, b"|NsC0|Ns", false),
            (Variant::Git, b"|NsC0~~", false),
            (Variant::Git, b"~~~~~", false),
            (Variant::Git, b"0\xFF", false),
            (Variant::Git, b"0 ", false),
        ];
        for (variant, data, expected) in test_cases {
            assert_eq!(
                is_valid(variant.values(), data),
                *expected,
                "variant={variant:?} data={data:?}"
            );
        }
    }

    #[test]
    fn fn_is_canonical_last_git() {
        let test_cases: &[(&[u8], bool)] = &[
            (b"", true),
            (b"00", true),
            (b"01", false),
            (b"|NsC0|Ns9", true),
            (b"|NsC0|NsA", false),
        ];
        for (data, expected) in test_cases {
            assert_eq!(is_canonical_last_git(data), *expected, "data={data:?}");
        }
    }

    /// Encodes 400 bytes with the chars of the `variant`.
    fn valid_data(variant: Variant) -> Vec<u8> {
        let bytes: Vec<u8> = (0..400u32).map(|i| (i * 167 + 13) as u8).collect();
        let mut valid: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); 500];
        encode(variant.chars(), &bytes, &mut valid);
        // SAFETY: Every byte was initialized above.
        valid.iter().map(|b| unsafe { b.assume_init() }).collect()
    }

    /// Checks `is_valid` on the `valid` data with the char at the index `i` replaced.
    ///
    /// The chars are one that isn't in the alphabet and one above 127.
    fn check_edited_char(variant: Variant, valid: &[u8], i: usize) {
        let (values, len): (&[u8; 256], usize) = (variant.values(), valid.len());
        for c in [b' ', 0xFF] {
            let mut data: Vec<u8> = valid.to_vec();
            data[i] = c;
            assert_eq!(
                is_valid(values, &data),
                expected_is_valid(values, &data),
                "variant={variant:?} len={len} i={i} c={c}"
            );
        }
    }

    /// Checks `is_valid` on the `valid` data with the group of the index `i` replaced.
    ///
    /// The groups are too big, just in range and just too big.
    fn check_edited_group(variant: Variant, valid: &[u8], i: usize) {
        let (values, len): (&[u8; 256], usize) = (variant.values(), valid.len());
        let start: usize = i / 5 * 5;
        if start + 5 > len {
            return;
        }
        for digits in [[84; 5], [82, 23, 54, 12, 0], [82, 23, 54, 12, 1]] {
            let group: [u8; 5] = digits.map(|digit| variant.chars()[digit as usize]);
            let mut data: Vec<u8> = valid.to_vec();
            data[start..start + 5].copy_from_slice(&group);
            assert_eq!(
                is_valid(values, &data),
                expected_is_valid(values, &data),
                "variant={variant:?} len={len} i={i} group={group:?}"
            );
        }
    }

    #[test]
    fn fn_is_valid_edited() {
        for variant in [Variant::Z85, Variant::Git] {
            let valid: Vec<u8> = valid_data(variant);
            for len in [0, 20, 99, 100, 120, 180, 200, 495, 500] {
                for i in 0..len {
                    check_edited_char(variant, &valid[..len], i);
                    check_edited_group(variant, &valid[..len], i);
                }
                assert!(
                    is_valid(variant.values(), &valid[..len]) || len % 5 == 1,
                    "variant={variant:?} len={len}"
                );
            }
        }
    }

    #[test]
    fn ascii85_validator_simd() {
        for body in edited_bodies() {
            let mut scalar: Ascii85Validator<false, true> = Ascii85Validator;
            let expected: bool = walk(
                &body,
                &mut Scalar {
                    visitor: &mut scalar,
                },
            )
            .is_some();
            let result: bool = walk(&body, &mut Ascii85Validator::<false, true>).is_some();
            assert_eq!(result, expected, "body={body:?}");
            let mut scalar: Ascii85Validator<true, true> = Ascii85Validator;
            let expected: bool = walk(
                &body,
                &mut Scalar {
                    visitor: &mut scalar,
                },
            )
            .is_some();
            let result: bool = walk(&body, &mut Ascii85Validator::<true, true>).is_some();
            assert_eq!(result, expected, "body={body:?}");
        }
    }

    #[test]
    fn fn_is_valid_ascii85() {
        let test_cases: &[(&[u8], bool, bool)] = &[
            (b"<~~>", true, true),
            (b"<~z~>", true, true),
            (b"<~87cURD_*#4DfTZ)+T~>", true, true),
            (b"<~s8W-!s8W*~>", true, true),
            (b" <~z~>", true, false),
            (b"<~z~>\n", true, false),
            (b"<~ z~>", true, false),
            (b"<~87cUR\nD]i~>", true, false),
            (b"z~>", true, false),
            (b"z", true, false),
            (b"", true, false),
            (b"<~!!!!!~>", true, false),
            (b"<~!!~>", true, true),
            (b"<~!\"~>", true, false),
            (b"<~!~>", false, false),
            (b"<~!z!!!~>", false, false),
            (b"<~uuuuu~>", false, false),
            (b"<~s8W-\"~>", false, false),
            (b"<~v!!!!~>", false, false),
            (b"<~z", false, false),
            (b"<~z~>~>", false, false),
            (b"<~\x01~>", false, false),
        ];
        for (data, valid, canonical) in test_cases {
            assert_eq!(is_valid_ascii85::<false>(data), *valid, "data={data:?}");
            assert_eq!(is_valid_ascii85::<true>(data), *canonical, "data={data:?}");
        }
    }

    /// Checks `is_valid` on the data of many chunks of the `variant`, with edits at their ends.
    fn check_long_chunks(variant: Variant) {
        let (chars, values): (&[u8; 85], &[u8; 256]) = (variant.chars(), variant.values());
        let mut data: Vec<u8> = vec![chars[0]; 2600];
        assert!(is_valid(values, &data), "variant={variant:?}");
        for i in [0, 79, 80, 1279, 1280, 2559, 2560, 2599] {
            data[i] = b' ';
            assert!(!is_valid(values, &data), "variant={variant:?} i={i}");
            data[i] = chars[0];
        }
        let overflow: [u8; 5] = [84; 5].map(|d| chars[d]);
        for start in [0, 1275, 1280, 2555, 2560, 2595] {
            data[start..start + 5].copy_from_slice(&overflow);
            assert!(
                !is_valid(values, &data),
                "variant={variant:?} start={start}"
            );
            data[start..start + 5].fill(chars[0]);
        }
    }

    #[test]
    fn is_valid_long_chunks() {
        // Z85 and Git data of many chunks, for the periodic early exit of the loop.
        for variant in [Variant::Z85, Variant::Git] {
            check_long_chunks(variant);
        }
    }

    #[test]
    fn is_valid_ascii85_long_lines() {
        // Ascii85 wrapped in lines of 75 chars.
        // Every line hits the 80-byte break and the 20-byte quad loop.
        let mut wrapped: Vec<u8> = b"<~".to_vec();
        for _ in 0..4 {
            wrapped.extend_from_slice(&[b'!'; 75]);
            wrapped.push(b'\n');
        }
        wrapped.extend_from_slice(b"~>");
        assert!(is_valid_ascii85::<false>(&wrapped));
        assert!(!is_valid_ascii85::<true>(&wrapped));
        let bad_pos: usize = 2 + 76 + 40;
        wrapped[bad_pos..bad_pos + 5].copy_from_slice(b"uuuuu");
        assert!(!is_valid_ascii85::<false>(&wrapped));
    }
}
