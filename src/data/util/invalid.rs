#[cfg(any(feature = "base-36", feature = "bech32", feature = "hex"))]
use crate::Case;
use crate::Error;
use core::fmt::{Arguments, Display, Formatter};

/// Creates the error for invalid encoded data, with the `reason` when `alloc` is enabled.
///
/// # Note
/// - This is out of line, since building the error inline slows down every call.
#[cold]
#[inline(never)]
pub(crate) fn invalid_data(reason: Arguments<'_>) -> Error {
    #[cfg(feature = "alloc")]
    let error: Error = Error::invalid_encoded_data_with(alloc::fmt::format(reason));
    #[cfg(not(feature = "alloc"))]
    let error: Error = {
        let _: Arguments = reason;
        Error::invalid_encoded_data()
    };
    error
}

/// Creates the error for the invalid char at the `index` of the `data`.
#[cold]
#[inline(never)]
pub(crate) fn invalid_char(data: &[u8], index: usize) -> Error {
    invalid_data(format_args!(
        "invalid {} at index {index}",
        CharName { c: data[index] }
    ))
}

/// Creates the error for data with the `len` of the counted `chars`, which breaks the length `rule` of the format.
#[cfg(any(
    feature = "base-32",
    feature = "base-45",
    feature = "base-64",
    feature = "base-85",
    feature = "bech32",
    feature = "hex"
))]
#[cold]
#[inline(never)]
pub(crate) fn invalid_len(chars: &str, len: usize, rule: Arguments<'_>) -> Error {
    invalid_data(format_args!("invalid number of {chars}: {len} ({rule})"))
}

/// Creates the error for valid data that isn't canonical, for the `reason`.
#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "base-64",
    feature = "base-85",
    feature = "bech32",
    feature = "hex"
))]
#[cold]
#[inline(never)]
pub(crate) fn non_canonical(reason: Arguments<'_>) -> Error {
    invalid_data(format_args!("not canonical: {reason}"))
}

/// Creates the error for the valid letter at the `index` of the `data`, which isn't in the case of the config.
#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "bech32",
    feature = "hex"
))]
#[cold]
#[inline(never)]
pub(crate) fn other_case(data: &[u8], index: usize) -> Error {
    let c: u8 = data[index];
    let case: &str = if c.is_ascii_uppercase() {
        "uppercase"
    } else {
        "lowercase"
    };
    non_canonical(format_args!("{case} {} at index {index}", CharName { c }))
}

/// Creates the error for the valid `data` with a letter that isn't in the `case`: its first such letter.
#[cfg(any(feature = "base-36", feature = "bech32", feature = "hex"))]
#[cold]
#[inline(never)]
pub(crate) fn first_other_case(data: &[u8], case: Case) -> Error {
    let is_other_case = |c: &u8| match case {
        Case::Upper => c.is_ascii_lowercase(),
        Case::Lower => c.is_ascii_uppercase(),
    };
    let index: Option<usize> = data.iter().position(is_other_case);
    debug_assert!(index.is_some(), "the data has no letter in the other case");
    index.map_or_else(Error::invalid_encoded_data, |index| other_case(data, index))
}

/// Creates the error for the valid last char at the `index` of the `data`, which has unused bits set.
#[cfg(any(feature = "base-32", feature = "base-64"))]
#[cold]
#[inline(never)]
pub(crate) fn set_unused_bits(data: &[u8], index: usize) -> Error {
    non_canonical(format_args!(
        "the unused bits of the last {} at index {index} are set",
        CharName { c: data[index] }
    ))
}

/// Creates the error for the padding char at the `index` of the `data`, where the padding can't be.
#[cfg(any(feature = "base-32", feature = "base-64"))]
#[cold]
#[inline(never)]
pub(crate) fn misplaced_padding(data: &[u8], index: usize) -> Error {
    let padding: u8 = data[index];
    if data[index..].iter().all(|c| *c == padding) {
        invalid_data(format_args!("the padding at index {index} is too long"))
    } else {
        invalid_data(format_args!(
            "the padding at index {index} is not at the end"
        ))
    }
}

/// The name of a byte in an error: a printable ASCII char quoted, & any other byte in hex.
pub(crate) struct CharName {
    pub(crate) c: u8,
}

impl Display for CharName {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let c: u8 = self.c;
        if c.is_ascii_graphic() || c == b' ' {
            write!(f, "char {:?}", c as char)
        } else {
            write!(f, "byte 0x{c:02X}")
        }
    }
}

#[cfg(test)]
#[cfg(feature = "alloc")]
mod tests {
    use crate::Error;
    use crate::data::util::{invalid_char, invalid_data};
    use alloc::format;
    use alloc::string::{String, ToString};

    #[test]
    fn invalid_data_reason() {
        let error: Error = invalid_data(format_args!("odd number of chars: {}", 3));
        assert_eq!(
            error.to_string(),
            "invalid encoded data: odd number of chars: 3"
        );
    }

    #[test]
    fn invalid_char_reason() {
        let test_cases: &[(&[u8], usize, &str)] = &[
            (b"ab!", 2, "invalid char '!' at index 2"),
            (b"a b", 1, "invalid char ' ' at index 1"),
            (b"'", 0, "invalid char '\\'' at index 0"),
            (b"a\x00", 1, "invalid byte 0x00 at index 1"),
            (b"\x7F", 0, "invalid byte 0x7F at index 0"),
            (b"a\xC3\xA9", 1, "invalid byte 0xC3 at index 1"),
        ];
        for (data, index, reason) in test_cases {
            let expected: String = format!("invalid encoded data: {reason}");
            assert_eq!(
                invalid_char(data, *index).to_string(),
                expected,
                "data={data:?}"
            );
        }
    }
}
