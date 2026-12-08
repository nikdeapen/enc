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

#[cfg(test)]
#[cfg(feature = "alloc")]
mod tests {
    use crate::Error;
    use crate::data::util::invalid_data;
    use alloc::string::ToString;

    #[test]
    fn invalid_data_reason() {
        let error: Error = invalid_data(format_args!("odd number of chars: {}", 3));
        assert_eq!(
            error.to_string(),
            "invalid encoded data: odd number of chars: 3"
        );
    }
}
