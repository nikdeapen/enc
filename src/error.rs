#[cfg(feature = "alloc")]
use alloc::boxed::Box;
use core::fmt::{Display, Formatter};
#[cfg(feature = "std")]
use std::io;
#[cfg(feature = "std")]
use std::io::ErrorKind;

/// An error processing encoded data.
#[non_exhaustive]
#[derive(Debug)]
pub enum Error {
    /// A data streaming error.
    #[cfg(feature = "std")]
    Stream(io::Error),

    /// A length didn't fit in its integer type, like the length of a vec that grows past `usize::MAX`.
    IntegerOverflow,

    /// A target slice was shorter than the encoded or decoded result.
    InsufficientTargetSpace,

    /// The encoded data was invalid.
    ///
    /// This variant is `#[non_exhaustive]` so more context can be added to it without a breaking change.
    #[non_exhaustive]
    InvalidEncodedData {
        /// The underlying cause, when one is available.
        #[cfg(feature = "alloc")]
        reason: Option<Box<dyn core::error::Error + Sync + Send>>,
    },

    /// The value can't be encoded, like a value that nests deeper than its format allows.
    ///
    /// This variant is `#[non_exhaustive]` so more context can be added to it without a breaking change.
    #[non_exhaustive]
    InvalidValue {
        /// The underlying cause, when one is available.
        #[cfg(feature = "alloc")]
        reason: Option<Box<dyn core::error::Error + Sync + Send>>,
    },
}

impl Error {
    //! Construction

    /// Creates an error for invalid encoded data.
    #[must_use]
    pub fn invalid_encoded_data() -> Self {
        Self::InvalidEncodedData {
            #[cfg(feature = "alloc")]
            reason: None,
        }
    }

    /// Creates an error for invalid encoded data with the underlying `reason`.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn invalid_encoded_data_with<R>(reason: R) -> Self
    where
        R: Into<Box<dyn core::error::Error + Sync + Send>>,
    {
        Self::InvalidEncodedData {
            reason: Some(reason.into()),
        }
    }

    /// Creates an error for a value that can't be encoded.
    #[must_use]
    pub fn invalid_value() -> Self {
        Self::InvalidValue {
            #[cfg(feature = "alloc")]
            reason: None,
        }
    }

    /// Creates an error for a value that can't be encoded, with the underlying `reason`.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn invalid_value_with<R>(reason: R) -> Self
    where
        R: Into<Box<dyn core::error::Error + Sync + Send>>,
    {
        Self::InvalidValue {
            reason: Some(reason.into()),
        }
    }
}

#[cfg(feature = "std")]
impl From<Error> for io::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Stream(error) => error,
            Error::IntegerOverflow => Self::new(ErrorKind::InvalidInput, error),
            Error::InsufficientTargetSpace => Self::new(ErrorKind::InvalidInput, error),
            Error::InvalidEncodedData { .. } => Self::new(ErrorKind::InvalidData, error),
            Error::InvalidValue { .. } => Self::new(ErrorKind::InvalidInput, error),
        }
    }
}

#[cfg(feature = "std")]
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Stream(error)
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self {
            #[cfg(feature = "std")]
            Self::Stream(error) => write!(f, "{}", error),
            Self::IntegerOverflow => write!(f, "integer overflow"),
            Self::InsufficientTargetSpace => write!(f, "insufficient target space"),
            #[cfg(feature = "alloc")]
            Self::InvalidEncodedData {
                reason: Some(reason),
            } => write!(f, "invalid encoded data: {reason}"),
            Self::InvalidEncodedData { .. } => write!(f, "invalid encoded data"),
            #[cfg(feature = "alloc")]
            Self::InvalidValue {
                reason: Some(reason),
            } => write!(f, "invalid value: {reason}"),
            Self::InvalidValue { .. } => write!(f, "invalid value"),
        }
    }
}

/// The [Display] includes the cause, so the `source` skips to the cause's own source.
impl core::error::Error for Error {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            #[cfg(feature = "std")]
            Self::Stream(error) => core::error::Error::source(error),
            #[cfg(feature = "alloc")]
            Self::InvalidEncodedData {
                reason: Some(reason),
            } => reason.source(),
            #[cfg(feature = "alloc")]
            Self::InvalidValue {
                reason: Some(reason),
            } => reason.source(),
            _ => None,
        }
    }
}

#[cfg(test)]
#[cfg(feature = "std")]
mod tests {
    use crate::Error;
    use std::io;
    use std::io::ErrorKind;

    #[test]
    fn io_error_from_error() {
        let test_cases: Vec<(Error, ErrorKind)> = vec![
            (Error::from(io::Error::other("closed")), ErrorKind::Other),
            (Error::IntegerOverflow, ErrorKind::InvalidInput),
            (Error::InsufficientTargetSpace, ErrorKind::InvalidInput),
            (Error::invalid_encoded_data(), ErrorKind::InvalidData),
            (Error::invalid_value(), ErrorKind::InvalidInput),
        ];
        for (error, expected) in test_cases {
            let message: String = error.to_string();
            let io_error: io::Error = io::Error::from(error);
            assert_eq!(io_error.kind(), expected, "error={message}");
            assert_eq!(io_error.to_string(), message, "error={message}");
        }
    }

    #[test]
    fn display_and_source() {
        let error: Error = Error::invalid_encoded_data_with("odd number of bytes: 3");
        assert_eq!(
            error.to_string(),
            "invalid encoded data: odd number of bytes: 3"
        );
        assert!(core::error::Error::source(&error).is_none());

        let error: Error = Error::invalid_value_with("nested too deep");
        assert_eq!(error.to_string(), "invalid value: nested too deep");
        assert!(core::error::Error::source(&error).is_none());

        let error: Error = Error::from(io::Error::other("closed"));
        assert_eq!(error.to_string(), "closed");
        assert!(core::error::Error::source(&error).is_none());
    }
}
