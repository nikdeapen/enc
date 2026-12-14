use crate::Encoder;
use alloc::boxed::Box;
use alloc::string::String;

/// Responsible for encoding binary data as UTF-8 encoded text.
///
/// # Examples
/// ```
/// use enc::StringEncoder;
/// use enc::hex::Hex;
///
/// fn to_literal(encoder: &impl StringEncoder, data: &[u8]) -> String {
///     let mut literal: String = String::from("0x");
///     encoder.encode_to_string(data, &mut literal);
///     literal
/// }
///
/// assert_eq!(to_literal(&Hex::UPPER, b"\xCA\xFE"), "0xCAFE");
/// ```
pub trait StringEncoder: Encoder {
    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any string that grows that far.
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize;

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any string that grows that far.
    #[must_use]
    fn encode_as_string(&self, data: &[u8]) -> String {
        let mut string: String = String::default();
        self.encode_to_string(data, &mut string);
        string
    }
}

impl<T: StringEncoder + ?Sized> StringEncoder for &T {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        (**self).encode_to_string(data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        (**self).encode_as_string(data)
    }
}

impl<T: StringEncoder + ?Sized> StringEncoder for &mut T {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        (**self).encode_to_string(data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        (**self).encode_as_string(data)
    }
}

impl<T: StringEncoder + ?Sized> StringEncoder for Box<T> {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        (**self).encode_to_string(data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        (**self).encode_as_string(data)
    }
}
