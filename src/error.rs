#[cfg(feature = "alloc")]
use alloc::boxed::Box;
use core::fmt::{Debug, Display, Formatter};
#[cfg(feature = "std")]
use std::io;
#[cfg(feature = "std")]
use std::io::ErrorKind;

/// The details of invalid encoded data.
///
/// The fields are private so the layout can evolve without a breaking change.
pub struct InvalidEncodedData {
    #[cfg(feature = "alloc")]
    inner: Box<InvalidEncodedDataInner>,
    #[cfg(not(feature = "alloc"))]
    inner: InvalidEncodedDataInner,
}

/// The inner fields of [InvalidEncodedData].
#[derive(Default)]
struct InvalidEncodedDataInner {
    /// The index of the byte where the data is invalid, from the start of the encoded data, when it is known.
    index: Option<usize>,

    /// Why the data is invalid, as a static message that needs no `alloc`.
    message: Option<&'static str>,

    /// The underlying cause, when one is available.
    #[cfg(feature = "alloc")]
    reason: Option<Box<dyn core::error::Error + Sync + Send>>,
}

impl InvalidEncodedData {
    //! Construction

    /// Creates empty invalid encoded data details.
    #[must_use]
    pub fn new() -> Self {
        Self::from_inner(InvalidEncodedDataInner::default())
    }

    /// Creates invalid encoded data details from its parts.
    #[cfg(any(
        feature = "base-32",
        feature = "base-36",
        feature = "base-45",
        feature = "base-58",
        feature = "base-62",
        feature = "base-64",
        feature = "base-85",
        feature = "bech32",
        feature = "hex",
        feature = "percent"
    ))]
    pub(crate) fn from_parts(
        index: Option<usize>,
        message: Option<&'static str>,
        #[cfg(feature = "alloc")] reason: Option<Box<dyn core::error::Error + Sync + Send>>,
    ) -> Self {
        Self::from_inner(InvalidEncodedDataInner {
            index,
            message,
            #[cfg(feature = "alloc")]
            reason,
        })
    }

    /// Wraps the inner fields, boxing them when `alloc` is enabled.
    fn from_inner(inner: InvalidEncodedDataInner) -> Self {
        #[cfg(feature = "alloc")]
        let inner: Box<InvalidEncodedDataInner> = Box::new(inner);
        Self { inner }
    }
}

impl Default for InvalidEncodedData {
    fn default() -> Self {
        Self::new()
    }
}

impl InvalidEncodedData {
    //! Properties

    /// Gets the index of the byte where the encoded data is invalid, from the start of the encoded data, when it is known.
    #[must_use]
    pub fn index(&self) -> Option<usize> {
        self.inner.index
    }

    /// Gets why the encoded data is invalid, as a static message, when it is known.
    #[must_use]
    pub fn message(&self) -> Option<&'static str> {
        self.inner.message
    }

    /// Gets the underlying cause of why the encoded data is invalid, when one is available.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn reason(&self) -> Option<&(dyn core::error::Error + Sync + Send + 'static)> {
        self.inner.reason.as_deref()
    }
}

impl InvalidEncodedData {
    //! Context

    /// Sets the `index` of the byte where the encoded data is invalid.
    #[must_use]
    pub fn with_index(mut self, index: usize) -> Self {
        self.inner.index = Some(index);
        self
    }

    /// Sets the static `message` explaining why the encoded data is invalid.
    #[must_use]
    pub fn with_message(mut self, message: &'static str) -> Self {
        self.inner.message = Some(message);
        self
    }

    /// Sets the underlying `reason` explaining why the encoded data is invalid.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn with_reason<R>(mut self, reason: R) -> Self
    where
        R: Into<Box<dyn core::error::Error + Sync + Send>>,
    {
        self.inner.reason = Some(reason.into());
        self
    }

    /// Adds the `offset` to the index, for encoded data that starts at the `offset` of bigger data.
    ///
    /// # Note
    /// - An error without an index is returned as it is.
    #[must_use]
    pub fn with_offset(mut self, offset: usize) -> Self {
        if let Some(index) = &mut self.inner.index {
            *index = index.saturating_add(offset);
        }
        self
    }
}

impl Debug for InvalidEncodedData {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let mut s = f.debug_struct("InvalidEncodedData");
        s.field("index", &self.inner.index)
            .field("message", &self.inner.message);
        #[cfg(feature = "alloc")]
        s.field("reason", &self.inner.reason);
        s.finish()
    }
}

impl Display for InvalidEncodedData {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        write!(f, "invalid encoded data")?;
        if let Some(index) = self.inner.index {
            write!(f, " at index {index}")?;
        }
        #[cfg(feature = "alloc")]
        if let Some(reason) = &self.inner.reason {
            return write!(f, ": {reason}");
        }
        if let Some(message) = self.inner.message {
            write!(f, ": {message}")?;
        }
        Ok(())
    }
}

/// The [Display] includes the cause, so the `source` skips to the cause's own source.
impl core::error::Error for InvalidEncodedData {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        #[cfg(feature = "alloc")]
        if let Some(reason) = &self.inner.reason {
            return reason.source();
        }
        None
    }
}

/// An error processing encoded data.
///
/// # Examples
/// ```
/// use enc::Error;
/// use enc::hex::Hex;
///
/// let error: Error = Hex::LOWER.validate("48z9").unwrap_err();
/// assert!(matches!(error, Error::InvalidEncodedData(_)));
/// assert_eq!(error.index(), Some(2));
/// assert_eq!(error.to_string(), "invalid encoded data at index 2: invalid char 'z'");
///
/// // The index moves with the data, like data after a 10 byte header.
/// assert_eq!(error.with_offset(10).index(), Some(12));
/// ```
#[non_exhaustive]
#[derive(Debug)]
pub enum Error {
    /// A target slice was shorter than the encoded or decoded result.
    InsufficientTargetSpace,

    /// The encoded data was invalid.
    InvalidEncodedData(InvalidEncodedData),
}

impl From<InvalidEncodedData> for Error {
    fn from(details: InvalidEncodedData) -> Self {
        Self::InvalidEncodedData(details)
    }
}

impl Error {
    //! Construction

    /// Creates an error for invalid encoded data.
    #[must_use]
    pub fn invalid_encoded_data() -> Self {
        Self::InvalidEncodedData(InvalidEncodedData::new())
    }

    /// Creates an error for invalid encoded data, with the static `message` of why.
    #[must_use]
    pub fn invalid_encoded_data_message(message: &'static str) -> Self {
        Self::InvalidEncodedData(InvalidEncodedData::new().with_message(message))
    }

    /// Creates an error for invalid encoded data, with the `index` of the byte where it is invalid and the `message` of why.
    #[must_use]
    pub fn invalid_encoded_data_at(index: usize, message: &'static str) -> Self {
        Self::InvalidEncodedData(
            InvalidEncodedData::new()
                .with_index(index)
                .with_message(message),
        )
    }

    /// Creates an error for invalid encoded data with the underlying `reason`.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn invalid_encoded_data_with<R>(reason: R) -> Self
    where
        R: Into<Box<dyn core::error::Error + Sync + Send>>,
    {
        Self::InvalidEncodedData(InvalidEncodedData::new().with_reason(reason))
    }
}

impl Error {
    //! Properties

    /// Gets the index of the byte where the encoded data is invalid, from the start of the encoded data, when it is known.
    #[must_use]
    pub fn index(&self) -> Option<usize> {
        match self {
            Self::InvalidEncodedData(details) => details.index(),
            _ => None,
        }
    }

    /// Gets why the encoded data is invalid, as a static message, when it is known.
    #[must_use]
    pub fn message(&self) -> Option<&'static str> {
        match self {
            Self::InvalidEncodedData(details) => details.message(),
            _ => None,
        }
    }

    /// Gets the underlying cause of why the encoded data is invalid, when one is available.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn reason(&self) -> Option<&(dyn core::error::Error + Sync + Send + 'static)> {
        match self {
            Self::InvalidEncodedData(details) => details.reason(),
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
    pub fn with_offset(self, offset: usize) -> Self {
        match self {
            Self::InvalidEncodedData(details) => {
                Self::InvalidEncodedData(details.with_offset(offset))
            }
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
            Self::InvalidEncodedData(details) => Display::fmt(details, f),
        }
    }
}

/// The [Display] includes the cause, so the `source` skips to the cause's own source.
impl core::error::Error for Error {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::InvalidEncodedData(details) => details.source(),
            _ => None,
        }
    }
}

#[cfg(test)]
#[cfg(feature = "std")]
mod tests {
    use crate::{Error, InvalidEncodedData};
    use std::io;
    use std::io::ErrorKind;

    #[test]
    fn size() {
        assert_eq!(core::mem::size_of::<Error>(), core::mem::size_of::<usize>());
        assert_eq!(
            core::mem::size_of::<Result<usize, Error>>(),
            2 * core::mem::size_of::<usize>()
        );
    }

    #[test]
    fn io_error_from_error() {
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
    fn index_with_offset() {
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
    fn display_reason_over_message() {
        let error: Error = Error::from(
            InvalidEncodedData::new()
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
    fn display_and_source() {
        let error: Error = Error::invalid_encoded_data_with("odd number of bytes: 3");
        assert_eq!(
            error.to_string(),
            "invalid encoded data: odd number of bytes: 3"
        );
        assert!(core::error::Error::source(&error).is_none());
    }
}
