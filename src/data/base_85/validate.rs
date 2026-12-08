use crate::Error;
use crate::base_85::Variant;
use crate::data::base_85::ascii85::{Frame, Visitor, is_whitespace, split_frame, walk};
use crate::data::base_85::decode::{last_digits, last_value};
use crate::data::base_85::encode::{ASCII85_START, block_digits};
use crate::data::base_85::variant::INVALID;
use crate::data::util::{all, invalid_char, invalid_data};

/// Checks if the Z85 or Git `data` is valid with the char `values`: chars of the alphabet with groups that fit in 4 bytes.
///
/// # Note
/// - A short last group must have 2 to 4 chars, so Z85 checks its length first.
#[inline]
pub(crate) fn is_valid(values: &[u8; 256], data: &[u8]) -> bool {
    let (groups, last): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    all(data, |c| values[c as usize] != INVALID)
        && groups
            .iter()
            .all(|group| is_in_range(group.map(|c| values[c as usize])))
        && (last.is_empty() || is_last_in_range(last_digits(values, last), last.len()))
}

/// Checks if the last group of the valid Git `data` is canonical, since the full groups always are.
#[inline]
pub(crate) fn is_canonical_last_git(data: &[u8]) -> bool {
    let last: &[u8] = data.as_chunks::<5>().1;
    let digits: [u8; 5] = last_digits(Variant::Git.values(), last);
    last.is_empty() || is_canonical_last(digits, last.len())
}

/// Checks if the 5 `digits`, which are less than 85, fit in 4 bytes.
#[inline(always)]
fn is_in_range(digits: [u8; 5]) -> bool {
    // The digits below `[82, 23, 54, 12, 0]` are at most `u32::MAX`, so most groups only check the first.
    digits[0] < 82
        || digits
            .iter()
            .fold(0u64, |value, digit| value * 85 + *digit as u64)
            <= u32::MAX as u64
}

/// Checks if the `len` `digits` of a short last group, which are less than 85, are 2 to 4 that fit in 4 bytes.
#[inline(always)]
fn is_last_in_range(digits: [u8; 5], len: usize) -> bool {
    let mut digits: [u8; 5] = digits;
    digits[len..].fill(84);
    len >= 2 && is_in_range(digits)
}

/// Checks if the `len` `digits` of a valid short last group are the digits that encode its bytes.
#[inline(always)]
fn is_canonical_last(digits: [u8; 5], len: usize) -> bool {
    // The bytes are the first `len - 1` bytes of the value, & the encoding pads them with zeros.
    let bytes: u32 = last_value(digits, len) & !(u32::MAX >> (8 * (len - 1)));
    block_digits(bytes)[..len] == digits[..len]
}

/// Checks if the Ascii85 `data` is valid, or canonical if `CANONICAL`.
#[inline]
pub(crate) fn is_valid_ascii85<const CANONICAL: bool>(data: &[u8]) -> bool {
    let (body, frame): (&[u8], Frame) = split_frame(data);
    let frame_ok: bool = match frame {
        Frame::Exact => true,
        Frame::Loose => !CANONICAL,
        Frame::Open => false,
    };
    frame_ok && walk(body, &mut Ascii85Validator::<CANONICAL>).is_some()
}

/// Checks the parts of an Ascii85 body, & also that they are canonical if `CANONICAL`.
struct Ascii85Validator<const CANONICAL: bool>;

impl<const CANONICAL: bool> Visitor for Ascii85Validator<CANONICAL> {
    fn group(&mut self, digits: [u8; 5]) -> Option<()> {
        // The encoding writes a block of zeros as `z`.
        let canonical: bool = !CANONICAL || digits != [0; 5];
        (is_digits(&digits) && is_in_range(digits) && canonical).then_some(())
    }

    fn zeros(&mut self) -> Option<()> {
        Some(())
    }

    fn whitespace(&mut self) -> Option<()> {
        (!CANONICAL).then_some(())
    }

    fn last(&mut self, digits: [u8; 5], len: usize) -> Option<()> {
        let valid: bool = is_digits(&digits[..len]) && is_last_in_range(digits, len);
        (valid && (!CANONICAL || is_canonical_last(digits, len))).then_some(())
    }
}

/// Checks if every one of the `digits` is less than 85.
#[inline(always)]
fn is_digits(digits: &[u8]) -> bool {
    digits.iter().all(|digit| *digit < 85)
}

/// Creates the error for the first group of the Z85 or Git `data` that is too big for 4 bytes, with the char `values`.
///
/// # Note
/// - The chars of the `data` are valid, & so is its length.
#[cold]
#[inline(never)]
pub(crate) fn too_big_error(values: &[u8; 256], data: &[u8]) -> Error {
    let (groups, last): (&[[u8; 5]], &[u8]) = data.as_chunks::<5>();
    let digits = |group: &[u8; 5]| group.map(|c| values[c as usize]);
    match groups.iter().position(|group| !is_in_range(digits(group))) {
        Some(i) => group_error("group", i * 5, digits(&groups[i])),
        None => last_error(
            data.len() - last.len(),
            last_digits(values, last),
            last.len(),
        ),
    }
}

/// Creates the error for the invalid Ascii85 `data`.
#[cold]
#[inline(never)]
pub(crate) fn invalid_ascii85_error(data: &[u8]) -> Error {
    let (body, frame): (&[u8], Frame) = split_frame(data);
    let offset: usize = body.as_ptr().addr() - data.as_ptr().addr();
    if frame == Frame::Open {
        let start: usize = offset - ASCII85_START.len();
        invalid_data(format_args!(
            "the `<~` at index {start} has no `~>` at the end"
        ))
    } else {
        invalid_ascii85_body_error(data, body, offset)
    }
}

/// Creates the error for the invalid Ascii85 `body` at the `offset` of the `data`.
///
/// # Note
/// - This walks the `body` char by char like `walk`, but it tracks the index of each char.
fn invalid_ascii85_body_error(data: &[u8], body: &[u8], offset: usize) -> Error {
    let mut digits: [u8; 5] = [0; 5];
    let mut len: usize = 0;
    let mut start: usize = offset;
    for (index, c) in (offset..).zip(body) {
        if is_whitespace(*c) || (*c == b'z' && len == 0) {
            continue;
        } else if c.wrapping_sub(b'!') >= 85 {
            return invalid_char(data, index);
        }
        start = if len == 0 { index } else { start };
        digits[len] = c - b'!';
        len += 1;
        if len == 5 && !is_in_range(digits) {
            return group_error("group", start, digits);
        }
        len %= 5;
    }
    last_error(start, digits, len)
}

/// Creates the error for the short last group of `len` `digits` at the `index`, which has 1 char or is too big.
fn last_error(index: usize, digits: [u8; 5], len: usize) -> Error {
    let mut digits: [u8; 5] = digits;
    digits[len..].fill(84);
    match len {
        1 => invalid_data(format_args!("last group at index {index} has only 1 char")),
        2..=4 if !is_in_range(digits) => group_error("last group", index, digits),
        _ => Error::invalid_encoded_data(),
    }
}

/// Creates the error for the `name` group of 5 `digits` at the `index`, which is too big for 4 bytes.
fn group_error(name: &str, index: usize, digits: [u8; 5]) -> Error {
    let value: u64 = digits
        .iter()
        .fold(0, |value, digit| value * 85 + *digit as u64);
    invalid_data(format_args!(
        "{name} at index {index} is too big: {value} > {}",
        u32::MAX
    ))
}

#[cfg(test)]
mod tests {
    use crate::base_85::Variant;
    use crate::data::base_85::validate::{
        is_canonical_last, is_canonical_last_git, is_in_range, is_valid, is_valid_ascii85,
    };

    #[test]
    fn fn_is_in_range() {
        for first in 0..85 {
            for digits in [
                [first, 0, 0, 0, 0],
                [first, 84, 84, 84, 84],
                [first, 23, 54, 12, 0],
                [first, 23, 54, 12, 1],
            ] {
                let value: u64 = digits
                    .iter()
                    .fold(0, |value, digit| value * 85 + *digit as u64);
                assert_eq!(
                    is_in_range(digits),
                    value <= u32::MAX as u64,
                    "digits={digits:?}"
                );
            }
        }
    }

    #[test]
    fn fn_is_canonical_last() {
        // Every short last group of 2 or 3 digits, of which only the encodings of the bytes are canonical.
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
}
