use crate::Error;
#[cfg(feature = "alloc")]
use crate::util::append_to_vec_with;
#[cfg(feature = "alloc")]
use alloc::boxed::Box;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// Responsible for decoding binary data.
///
/// # Validation
/// - Decoding may skip validation for speed. Invalid data may then decode to unspecified bytes.
/// - Decoding never panics on invalid data. It may still fail with [Error::InvalidEncodedData].
/// - A [Validator](crate::Validator) checks the data first when invalid data must be rejected.
/// - The [Validated](crate::Validated) decoder does this.
///
/// # Examples
/// ```
/// use enc::Decoder;
/// use enc::base_64::Base64;
/// use enc::hex::Hex;
///
/// fn decode(decoder: &impl Decoder, data: &[u8]) -> Result<Vec<u8>, enc::Error> {
///     decoder.decode_as_vec(data)
/// }
///
/// assert_eq!(decode(&Hex::LOWER, b"486921")?, b"Hi!");
/// assert_eq!(decode(&Base64::STANDARD, b"SGkh")?, b"Hi!");
///
/// let mut target: [u8; 3] = [0; 3];
/// let len: usize = Hex::LOWER.decode_to_slice("486921", &mut target)?;
/// assert_eq!(&target[..len], b"Hi!");
/// # Ok::<(), enc::Error>(())
/// ```
pub trait Decoder {
    /// Gets the length of the decoded data or an upper bound of it.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded data can't decode to whole bytes. (ex: 3 hex
    ///   chars)
    ///
    /// # Note
    /// - It's at least the number of bytes [Self::decode_to_slice] writes for the same data.
    /// - It's `Ok(usize::MAX)` if the length overflows. No target can hold that.
    /// - Most formats get the exact length. Some only know it once they decode. (ex: base-58)
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error>;

    /// Decodes the data into a slice and gets the decoded length.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded data can't decode to whole bytes. (ex: 3 hex
    ///   chars)
    /// - [Error::InsufficientTargetSpace] if the `target` is shorter than the decoded length.
    ///
    /// # Note
    /// - A `target` as long as the [Self::decoded_len] always has room.
    /// - A `target` that is too short can be partly written.
    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error>;

    /// Appends the decoded data to a vec and gets the decoded length.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded data can't decode to whole bytes. (ex: 3 hex
    ///   chars)
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        append_to_vec_with(
            target,
            || self.decoded_len(data),
            |t: &mut [u8]| self.decode_to_slice(data, t),
        )
    }

    /// Decodes the data as a vec.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded data can't decode to whole bytes. (ex: 3 hex
    ///   chars)
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        let mut vec: Vec<u8> = Vec::default();
        self.decode_to_vec(data, &mut vec)?;
        Ok(vec)
    }
}

impl<T: Decoder + ?Sized> Decoder for &T {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        (**self).decoded_len(data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        (**self).decode_to_slice(data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        (**self).decode_to_vec(data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        (**self).decode_as_vec(data)
    }
}

impl<T: Decoder + ?Sized> Decoder for &mut T {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        (**self).decoded_len(data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        (**self).decode_to_slice(data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        (**self).decode_to_vec(data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        (**self).decode_as_vec(data)
    }
}

#[cfg(feature = "alloc")]
impl<T: Decoder + ?Sized> Decoder for Box<T> {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        (**self).decoded_len(data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        (**self).decode_to_slice(data, target)
    }

    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        (**self).decode_to_vec(data, target)
    }

    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        (**self).decode_as_vec(data)
    }
}
