#[cfg(any(feature = "base-36", feature = "bech32", feature = "hex"))]
use crate::Case;
use crate::{Error, InvalidEncodedDataError};
use core::fmt::{Arguments, Display, Formatter};

/// Creates the error for invalid encoded data at the `index`, with the static `message`.
///
/// # Note
/// - This is out of line, since building the error inline slows down every call.
#[cfg(any(
    feature = "base-32",
    feature = "base-64",
    feature = "base-85",
    feature = "bech32",
    feature = "percent"
))]
#[cold]
#[inline(never)]
pub(crate) fn invalid_at(index: Option<usize>, message: &'static str) -> Error {
    Error::from(InvalidEncodedDataError::from_parts(
        index,
        Some(message),
        #[cfg(feature = "alloc")]
        None,
    ))
}

/// Creates the error for invalid encoded data at the `index`, with the static `message`.
///
/// # Note
/// - The `reason` is only kept when `alloc` is enabled.
/// - The `reason` says more than the `message`, like the char or the length.
/// - The error shows the `reason` instead of the `message`.
/// - This is out of line, since building the error inline slows down every call.
#[cold]
#[inline(never)]
pub(crate) fn invalid_with(
    index: Option<usize>,
    message: &'static str,
    reason: Arguments<'_>,
) -> Error {
    #[cfg(not(feature = "alloc"))]
    let _: Arguments = reason;
    Error::from(InvalidEncodedDataError::from_parts(
        index,
        Some(message),
        #[cfg(feature = "alloc")]
        Some(alloc::fmt::format(reason).into()),
    ))
}

/// Creates the error for the invalid char at the `index` of the `data`.
///
/// # Panics
/// - If the `index` is out of bounds.
#[cold]
#[inline(never)]
pub(crate) fn invalid_char(data: &[u8], index: usize) -> Error {
    let c: u8 = data[index];
    invalid_with(
        Some(index),
        "invalid char",
        format_args!("invalid {}", CharName { c }),
    )
}

/// Creates the error for data with the `len` of the counted `chars`.
///
/// The `len` breaks the length `rule` of the format.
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
    invalid_with(
        None,
        "invalid number of chars",
        format_args!("invalid number of {chars}: {len} ({rule})"),
    )
}

/// Creates the error for the valid letter at the `index` of the `data`.
///
/// The letter isn't in the case of the config.
///
/// # Panics
/// - If the `index` is out of bounds.
#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "bech32",
    feature = "hex",
    feature = "percent"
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
    invalid_with(
        Some(index),
        "not canonical: letter in the other case",
        format_args!("not canonical: {case} {}", CharName { c }),
    )
}

/// Creates the error for the first letter of the valid `data` that isn't in the `case`.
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

/// Creates the error for the valid last char at the `index` of the `data`.
///
/// The char has unused bits set.
///
/// # Panics
/// - If the `index` is out of bounds.
#[cfg(any(feature = "base-32", feature = "base-64"))]
#[cold]
#[inline(never)]
pub(crate) fn set_unused_bits(data: &[u8], index: usize) -> Error {
    let c: u8 = data[index];
    let message: &str = "not canonical: the unused bits of the last char are set";
    invalid_with(
        Some(index),
        message,
        format_args!(
            "not canonical: the unused bits of the last {} are set",
            CharName { c }
        ),
    )
}

/// Creates the error for the padding char at the `index` of the `data`, where the padding can't be.
///
/// # Panics
/// - If the `index` is out of bounds.
#[cfg(any(feature = "base-32", feature = "base-64"))]
#[cold]
#[inline(never)]
pub(crate) fn misplaced_padding(data: &[u8], index: usize) -> Error {
    let padding: u8 = data[index];
    if data[index..].iter().all(|c| *c == padding) {
        invalid_at(Some(index), "the padding is too long")
    } else {
        invalid_at(Some(index), "the padding is not at the end")
    }
}

/// The name of a byte in an error.
///
/// A printable ASCII char is quoted, and any other byte is in hex.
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
mod tests {
    use crate::Error;
    #[cfg(any(
        feature = "base-32",
        feature = "base-64",
        feature = "base-85",
        feature = "bech32",
        feature = "percent"
    ))]
    use crate::util::invalid_at;
    use crate::util::{invalid_char, invalid_with};

    #[test]
    #[cfg(any(
        feature = "base-32",
        feature = "base-64",
        feature = "base-85",
        feature = "bech32",
        feature = "percent"
    ))]
    fn fn_invalid_at() {
        let error: Error = invalid_at(Some(3), "the padding is too long");
        assert_eq!(error.index(), Some(3));
        let expected: &str = "invalid encoded data at index 3: the padding is too long";
        assert_eq!(error.to_string(), expected);
    }

    #[test]
    fn fn_invalid_with() {
        let error: Error = invalid_with(
            None,
            "invalid number of chars",
            format_args!("invalid number of chars: {}", 3),
        );
        assert_eq!(error.index(), None);
        let expected: &str = if cfg!(feature = "alloc") {
            "invalid encoded data: invalid number of chars: 3"
        } else {
            "invalid encoded data: invalid number of chars"
        };
        assert_eq!(error.to_string(), expected);
    }

    #[test]
    fn fn_invalid_char() {
        let test_cases: &[(&[u8], usize, &str)] = &[
            (b"ab!", 2, "invalid char '!'"),
            (b"a b", 1, "invalid char ' '"),
            (b"'", 0, "invalid char '\\''"),
            (b"a\x00", 1, "invalid byte 0x00"),
            (b"\x7F", 0, "invalid byte 0x7F"),
            (b"a\xC3\xA9", 1, "invalid byte 0xC3"),
        ];
        for (data, index, reason) in test_cases {
            let error: Error = invalid_char(data, *index);
            assert_eq!(error.index(), Some(*index), "data={data:?}");
            let reason: &str = if cfg!(feature = "alloc") {
                reason
            } else {
                "invalid char"
            };
            let expected: String = format!("invalid encoded data at index {index}: {reason}");
            assert_eq!(error.to_string(), expected, "data={data:?}");
        }
    }
}
