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
/// let error: Error = Hex::LOWER.validate("48z9").unwrap_err();
/// assert!(matches!(error, Error::InvalidEncodedData { .. }));
/// assert_eq!(error.index(), Some(2));
/// assert_eq!(error.to_string(), "invalid encoded data at index 2: invalid char 'z'");
///
/// // The index moves with the data, like data after a 10 byte header.
/// assert_eq!(error.with_offset(10).index(), Some(12));
/// ```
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
        /// The index of the byte where the data is invalid, from the start of the encoded data, when it is known.
        index: Option<usize>,

        /// Why the data is invalid, as a static message that needs no `alloc`.
        message: Option<&'static str>,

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
    pub const fn invalid_encoded_data() -> Self {
        Self::InvalidEncodedData {
            index: None,
            message: None,
            #[cfg(feature = "alloc")]
            reason: None,
        }
    }

    /// Creates an error for invalid encoded data, with the `index` of the byte where it is invalid & the `message` of why.
    #[must_use]
    pub const fn invalid_encoded_data_at(index: usize, message: &'static str) -> Self {
        Self::InvalidEncodedData {
            index: Some(index),
            message: Some(message),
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
            index: None,
            message: None,
            reason: Some(reason.into()),
        }
    }

    /// Creates an error for a value that can't be encoded.
    #[must_use]
    pub const fn invalid_value() -> Self {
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

impl Error {
    //! Properties

    /// Gets the index of the byte where the encoded data is invalid, from the start of the encoded data, when it is known.
    #[must_use]
    pub const fn index(&self) -> Option<usize> {
        match self {
            Self::InvalidEncodedData { index, .. } => *index,
            _ => None,
        }
    }
}

impl Error {
    //! Context

    /// Adds the `offset` to the index, for encoded data that starts at the `offset` of bigger data.
    ///
    /// # Note
    /// - An error without an index is returned as it is.
    #[must_use]
    pub fn with_offset(mut self, offset: usize) -> Self {
        if let Self::InvalidEncodedData {
            index: Some(index), ..
        } = &mut self
        {
            *index = index.saturating_add(offset);
        }
        self
    }
}

impl Error {
    //! Display

    /// Writes the invalid encoded data error, with the `index` & the `reason`, or else the `message`.
    fn fmt_invalid_encoded_data(
        f: &mut Formatter<'_>,
        index: Option<usize>,
        message: Option<&'static str>,
        reason: Option<&dyn Display>,
    ) -> core::fmt::Result {
        write!(f, "invalid encoded data")?;
        if let Some(index) = index {
            write!(f, " at index {index}")?;
        }
        match (reason, message) {
            (Some(reason), _) => write!(f, ": {reason}"),
            (None, Some(message)) => write!(f, ": {message}"),
            (None, None) => Ok(()),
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
                index,
                message,
                reason,
            } => {
                let reason: Option<&dyn Display> = reason.as_ref().map(|r| r as &dyn Display);
                Self::fmt_invalid_encoded_data(f, *index, *message, reason)
            }
            #[cfg(not(feature = "alloc"))]
            Self::InvalidEncodedData { index, message } => {
                Self::fmt_invalid_encoded_data(f, *index, *message, None)
            }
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
                ..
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
    fn index_with_offset() {
        let error: Error = Error::invalid_encoded_data_at(3, "invalid char");
        assert_eq!(error.index(), Some(3));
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

        let error: Error = Error::invalid_encoded_data().with_offset(10);
        assert_eq!(error.index(), None);
        assert_eq!(error.to_string(), "invalid encoded data");

        let error: Error = Error::IntegerOverflow.with_offset(10);
        assert!(matches!(error, Error::IntegerOverflow));
    }

    #[test]
    fn display_reason_over_message() {
        let error: Error = Error::InvalidEncodedData {
            index: Some(2),
            message: Some("invalid char"),
            reason: Some("invalid char 'z'".into()),
        };
        assert_eq!(
            error.to_string(),
            "invalid encoded data at index 2: invalid char 'z'"
        );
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
