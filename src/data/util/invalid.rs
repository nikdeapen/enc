use crate::Error;
use core::fmt::Arguments;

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
///
/// # Note
/// - A printable ASCII char is shown quoted, & any other byte is shown in hex.
#[cold]
#[inline(never)]
pub(crate) fn invalid_char(data: &[u8], index: usize) -> Error {
    let c: u8 = data[index];
    if c.is_ascii_graphic() || c == b' ' {
        invalid_data(format_args!(
            "invalid char {:?} at index {index}",
            c as char
        ))
    } else {
        invalid_data(format_args!("invalid byte 0x{c:02X} at index {index}"))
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
