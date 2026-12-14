#[cfg(feature = "alloc")]
use alloc::boxed::Box;
use core::fmt::{Debug, DebugStruct, Display, Formatter};

/// The details of invalid encoded data.
///
/// The fields are private so the layout can evolve without a breaking change.
pub struct InvalidEncodedDataError {
    #[cfg(feature = "alloc")]
    inner: Box<InvalidEncodedDataInner>,
    #[cfg(not(feature = "alloc"))]
    inner: InvalidEncodedDataInner,
}

/// The inner fields of [InvalidEncodedDataError].
#[derive(Default)]
struct InvalidEncodedDataInner {
    /// The index of the invalid byte, from the start of the encoded data, when it is known.
    index: Option<usize>,

    /// Why the data is invalid, as a static message that needs no `alloc`.
    message: Option<&'static str>,

    /// The underlying cause, when one is available.
    #[cfg(feature = "alloc")]
    reason: Option<Box<dyn core::error::Error + Sync + Send>>,
}

impl InvalidEncodedDataError {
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

impl Default for InvalidEncodedDataError {
    fn default() -> Self {
        Self::new()
    }
}

impl InvalidEncodedDataError {
    //! Properties

    /// Gets the index of the invalid byte, from the start of the encoded data, when it is known.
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

impl InvalidEncodedDataError {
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

impl Display for InvalidEncodedDataError {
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

impl Debug for InvalidEncodedDataError {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let mut s: DebugStruct<'_, '_> = f.debug_struct("InvalidEncodedDataError");
        s.field("index", &self.inner.index)
            .field("message", &self.inner.message);
        #[cfg(feature = "alloc")]
        s.field("reason", &self.inner.reason);
        s.finish()
    }
}

/// The [Display] includes the cause, so the `source` skips to the cause's own source.
impl core::error::Error for InvalidEncodedDataError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        #[cfg(feature = "alloc")]
        if let Some(reason) = &self.inner.reason {
            return reason.source();
        }
        None
    }
}
