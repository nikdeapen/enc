#[cfg(feature = "alloc")]
use alloc::boxed::Box;
use core::fmt::{Display, Formatter};
#[cfg(feature = "std")]
use std::io;
#[cfg(feature = "std")]
use std::io::ErrorKind;

/// An error processing encoded data.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A data streaming error.
    #[cfg(feature = "std")]
    Stream(io::Error),

    /// An integer overflowed.
    IntegerOverflow,

    /// The target buffer had insufficient space.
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
}

impl Error {
    //! Construction

    /// Creates an error for invalid encoded data.
    pub fn invalid_encoded_data() -> Self {
        Self::InvalidEncodedData {
            #[cfg(feature = "alloc")]
            reason: None,
        }
    }

    /// Creates an error for invalid encoded data with the underlying `reason`.
    #[cfg(feature = "alloc")]
    pub fn invalid_encoded_data_with<R>(reason: R) -> Self
    where
        R: Into<Box<dyn core::error::Error + Sync + Send>>,
    {
        Self::InvalidEncodedData {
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
            _ => None,
        }
    }
}

#[cfg(test)]
#[cfg(feature = "std")]
mod tests {
    use crate::Error;
    use std::io;

    #[test]
    fn display_and_source() {
        let error: Error = Error::invalid_encoded_data_with("odd number of bytes: 3");
        assert_eq!(
            error.to_string(),
            "invalid encoded data: odd number of bytes: 3"
        );
        assert!(core::error::Error::source(&error).is_none());

        let error: Error = Error::from(io::Error::other("closed"));
        assert_eq!(error.to_string(), "closed");
        assert!(core::error::Error::source(&error).is_none());
    }
}
