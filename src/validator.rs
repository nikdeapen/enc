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
/// let error: enc::Error = Hex::LOWER.validate("48z9").expect_err("the data is invalid");
/// assert_eq!(error.to_string(), "invalid encoded data at index 2: invalid char 'z'");
///
/// // Either case is valid. Only the case of the config is canonical.
/// assert!(Hex::LOWER.is_valid("4A"));
/// assert!(!Hex::LOWER.is_canonical("4A"));
/// ```
pub trait Validator {
    /// Checks if the encoded data is valid.
    #[must_use]
    fn is_valid(&self, data: &[u8]) -> bool;

    /// Checks if the encoded data is canonical.
    ///
    /// # Note
    /// - Canonical data is valid and exactly what the encoding produces.
    /// - It round-trips byte for byte. It's the form to require when data is compared or hashed.
    #[must_use]
    fn is_canonical(&self, data: &[u8]) -> bool;

    /// Checks that the encoded data is valid.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the data is invalid by [Self::is_valid].
    ///
    /// # Note
    /// - The default error has no reason.
    /// - The validators of this crate give a reason when `alloc` is enabled.
    /// - Valid data is checked as fast as [Self::is_valid].
    /// - The reason is only found after [Self::is_valid] fails.
    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(Error::invalid_encoded_data())
        }
    }

    /// Checks that the encoded data is canonical.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the data isn't canonical by [Self::is_canonical].
    ///
    /// # Note
    /// - The default error has no reason.
    /// - The validators of this crate give a reason when `alloc` is enabled.
    /// - Canonical data is checked as fast as [Self::is_canonical].
    /// - The reason is only found after [Self::is_canonical] fails.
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
