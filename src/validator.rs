use crate::Error;
#[cfg(feature = "alloc")]
use alloc::boxed::Box;

/// Responsible for validating encoded data.
///
/// # Examples
/// ```
/// use enc::Validator;
/// use enc::hex::Hex;
///
/// fn is_hex(validator: &impl Validator, data: &str) -> bool {
///     validator.is_valid(data.as_bytes())
/// }
///
/// assert!(is_hex(&Hex::LOWER, "4869"));
/// assert!(!is_hex(&Hex::LOWER, "486"));
///
/// let error: enc::Error = Hex::LOWER.validate("48z9").unwrap_err();
/// assert_eq!(error.to_string(), "invalid encoded data at index 2: invalid char 'z'");
///
/// // Either case is valid, but only the case of the config is canonical.
/// assert!(Hex::LOWER.is_valid("4A"));
/// assert!(!Hex::LOWER.is_canonical("4A"));
/// ```
pub trait Validator {
    /// Checks if the encoded `data` is valid.
    #[must_use]
    fn is_valid(&self, data: &[u8]) -> bool;

    /// Checks if the encoded `data` is canonical: valid & exactly what the encoding produces.
    ///
    /// Canonical data round-trips byte for byte, so it's the form to require when encoded data is compared or hashed.
    #[must_use]
    fn is_canonical(&self, data: &[u8]) -> bool;

    /// Checks if the encoded `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// # Note
    /// - The default error has no reason, & the validators of this crate give one when `alloc` is enabled.
    /// - The reason is only found once the data is invalid, so valid data is checked as fast as `is_valid` checks it.
    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(Error::invalid_encoded_data())
        }
    }

    /// Checks if the encoded `data` is canonical, like `is_canonical`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid or isn't canonical.
    ///
    /// # Note
    /// - The default error has no reason, & the validators of this crate give one when `alloc` is enabled.
    /// - The reason is only found once the data isn't canonical, so canonical data is checked as fast as `is_canonical` checks it.
    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        if self.is_canonical(data) {
            Ok(())
        } else {
            Err(Error::invalid_encoded_data())
        }
    }
}

impl<T: Validator + ?Sized> Validator for &T {
    fn is_valid(&self, data: &[u8]) -> bool {
        (**self).is_valid(data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        (**self).is_canonical(data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        (**self).validate(data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        (**self).validate_canonical(data)
    }
}

impl<T: Validator + ?Sized> Validator for &mut T {
    fn is_valid(&self, data: &[u8]) -> bool {
        (**self).is_valid(data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        (**self).is_canonical(data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        (**self).validate(data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        (**self).validate_canonical(data)
    }
}

#[cfg(feature = "alloc")]
impl<T: Validator + ?Sized> Validator for Box<T> {
    fn is_valid(&self, data: &[u8]) -> bool {
        (**self).is_valid(data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        (**self).is_canonical(data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        (**self).validate(data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        (**self).validate_canonical(data)
    }
}
