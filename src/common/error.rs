use crate::InvalidEncodedDataError;
#[cfg(feature = "alloc")]
use alloc::boxed::Box;
use core::fmt::{Display, Formatter};
#[cfg(feature = "std")]
use std::io;
#[cfg(feature = "std")]
use std::io::ErrorKind;

/// An error processing encoded data.
///
/// # Examples
/// ```
/// use enc::Error;
/// use enc::hex::Hex;
///
/// let error: Error = Hex::LOWER.validate("48z9").expect_err("the data is invalid");
/// assert!(matches!(error, Error::InvalidEncodedData(_)));
/// assert_eq!(error.index(), Some(2));
/// assert_eq!(error.to_string(), "invalid encoded data at index 2: invalid char 'z'");
///
/// // The index moves with the data. (ex: data after a 10 byte header)
/// assert_eq!(error.with_offset(10).index(), Some(12));
/// ```
#[non_exhaustive]
#[derive(Debug)]
pub enum Error {
    /// A target slice was shorter than the encoded or decoded result.
    InsufficientTargetSpace,

    /// The encoded data was invalid.
    InvalidEncodedData(InvalidEncodedDataError),
}

impl Error {
    //! Construction

    /// Creates the [Error] for invalid encoded data.
    #[must_use]
    pub fn invalid_encoded_data() -> Self {
        Self::InvalidEncodedData(InvalidEncodedDataError::new())
    }

    /// Creates the [Error] for invalid encoded data with a message of why.
    #[must_use]
    pub fn invalid_encoded_data_message(message: &'static str) -> Self {
        Self::InvalidEncodedData(InvalidEncodedDataError::new().with_message(message))
    }

    /// Creates the [Error] for invalid encoded data at an index with a message of why.
    #[must_use]
    pub fn invalid_encoded_data_at(index: usize, message: &'static str) -> Self {
        Self::InvalidEncodedData(
            InvalidEncodedDataError::new()
                .with_index(index)
                .with_message(message),
        )
    }

    /// Creates the [Error] for invalid encoded data with an underlying reason.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn invalid_encoded_data_with<R>(reason: R) -> Self
    where
        R: Into<Box<dyn core::error::Error + Sync + Send>>,
    {
        Self::InvalidEncodedData(InvalidEncodedDataError::new().with_reason(reason))
    }
}

impl From<InvalidEncodedDataError> for Error {
    fn from(error: InvalidEncodedDataError) -> Self {
        Self::InvalidEncodedData(error)
    }
}

impl Error {
    //! Properties

    /// Gets the index of the invalid byte.
    ///
    /// # Note
    /// - The index is from the start of the encoded data.
    /// - It's `None` if it isn't known.
    #[must_use]
    pub fn index(&self) -> Option<usize> {
        match self {
            Self::InvalidEncodedData(error) => error.index(),
            _ => None,
        }
    }

    /// Gets the static message of why the data is invalid.
    ///
    /// # Note
    /// - It's `None` if it isn't known.
    #[must_use]
    pub fn message(&self) -> Option<&'static str> {
        match self {
            Self::InvalidEncodedData(error) => error.message(),
            _ => None,
        }
    }

    /// Gets the underlying reason why the data is invalid.
    ///
    /// # Note
    /// - It's `None` if there isn't one.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn reason(&self) -> Option<&(dyn core::error::Error + Sync + Send + 'static)> {
        match self {
            Self::InvalidEncodedData(error) => error.reason(),
            _ => None,
        }
    }
}

impl Error {
    //! Context

    /// Adds an offset to the index.
    ///
    /// # Note
    /// - Use this for encoded data that starts at the `offset` of bigger data.
    /// - An error without an index is returned as it is.
    #[must_use]
    pub fn with_offset(self, offset: usize) -> Self {
        match self {
            Self::InvalidEncodedData(error) => Self::InvalidEncodedData(error.with_offset(offset)),
            other => other,
        }
    }
}

#[cfg(feature = "std")]
impl From<Error> for io::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::InsufficientTargetSpace => Self::new(ErrorKind::InvalidInput, error),
            Error::InvalidEncodedData(_) => Self::new(ErrorKind::InvalidData, error),
        }
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InsufficientTargetSpace => write!(f, "insufficient target space"),
            Self::InvalidEncodedData(error) => Display::fmt(error, f),
        }
    }
}

impl core::error::Error for Error {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        // The [Display] includes the cause. This skips to the cause's own source.
        match self {
            Self::InvalidEncodedData(error) => error.source(),
            _ => None,
        }
    }
}

#[cfg(test)]
#[cfg(feature = "std")]
mod tests {
    use super::*;

    #[test]
    fn fits_in_a_usize() {
        assert_eq!(core::mem::size_of::<Error>(), core::mem::size_of::<usize>());
        assert_eq!(
            core::mem::size_of::<Result<usize, Error>>(),
            2 * core::mem::size_of::<usize>()
        );
    }

    #[test]
    fn converts_to_an_io_error() {
        let test_cases: Vec<(Error, ErrorKind)> = vec![
            (Error::InsufficientTargetSpace, ErrorKind::InvalidInput),
            (Error::invalid_encoded_data(), ErrorKind::InvalidData),
        ];
        for (error, expected) in test_cases {
            let message: String = error.to_string();
            let io_error: io::Error = io::Error::from(error);
            assert_eq!(io_error.kind(), expected, "error={message}");
            assert_eq!(io_error.to_string(), message, "error={message}");
        }
    }

    #[test]
    fn adds_the_offset_to_the_index() {
        let error: Error = Error::invalid_encoded_data_at(3, "invalid char");
        assert_eq!(error.index(), Some(3));
        assert_eq!(error.message(), Some("invalid char"));
        assert_eq!(
            error.to_string(),
            "invalid encoded data at index 3: invalid char"
        );

        let error: Error = error.with_offset(10);
        assert_eq!(error.index(), Some(13));
        assert_eq!(
            error.to_string(),
            "invalid encoded data at index 13: invalid char"
        );

        let error: Error = Error::invalid_encoded_data_at(usize::MAX, "invalid char");
        assert_eq!(error.with_offset(1).index(), Some(usize::MAX));
    }

    #[test]
    fn ignores_the_offset_without_an_index() {
        let error: Error = Error::invalid_encoded_data_message("invalid length");
        assert_eq!(error.index(), None);
        assert_eq!(error.message(), Some("invalid length"));
        assert_eq!(error.to_string(), "invalid encoded data: invalid length");

        let error: Error = Error::invalid_encoded_data().with_offset(10);
        assert_eq!(error.index(), None);
        assert_eq!(error.message(), None);
        assert_eq!(error.to_string(), "invalid encoded data");

        let error: Error = Error::InsufficientTargetSpace.with_offset(10);
        assert!(matches!(error, Error::InsufficientTargetSpace));
    }

    #[test]
    fn displays_the_reason_over_the_message() {
        let error: Error = Error::from(
            InvalidEncodedDataError::new()
                .with_index(2)
                .with_message("invalid char")
                .with_reason("invalid char 'z'"),
        );
        assert_eq!(error.index(), Some(2));
        assert_eq!(error.message(), Some("invalid char"));
        assert_eq!(
            error.reason().map(ToString::to_string).as_deref(),
            Some("invalid char 'z'")
        );
        assert_eq!(
            error.to_string(),
            "invalid encoded data at index 2: invalid char 'z'"
        );
    }

    #[test]
    fn displays_the_reason_and_has_no_source() {
        let error: Error = Error::invalid_encoded_data_with("odd number of bytes: 3");
        assert_eq!(
            error.to_string(),
            "invalid encoded data: odd number of bytes: 3"
        );
        assert!(core::error::Error::source(&error).is_none());
    }
}
