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
/// - Decoding may skip validating the data for speed, so invalid data may decode to unspecified bytes.
/// - Decoding never panics on invalid data, but it may still fail with `InvalidEncodedData`.
/// - A `Validator` checks the data first when invalid data must be rejected, as `Validated` does.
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
    /// Gets the length of the decoded `data`, or an upper bound of it.
    ///
    /// The result must be at least the number of bytes `decode_to_slice` will write for the same `data`.
    ///
    /// Returns `Ok(usize::MAX)` if the length overflows, which no target can hold.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if no valid data of the format has the length of the `data`.
    ///
    /// # Note
    /// - Most formats get the exact length, but some only know it once they decode, like base-58.
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error>;

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if no valid data of the format has the length of the `data`.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    ///
    /// # Note
    /// - A `target` as long as the `decoded_len` always has room.
    /// - A `target` that is too short can be partly written.
    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error>;

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if no valid data of the format has the length of the `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        append_to_vec_with(
            target,
            || self.decoded_len(data),
            |t| self.decode_to_slice(data, t),
        )
    }

    /// Decodes the `data` as a vec.
    ///
    /// Returns the vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if no valid data of the format has the length of the `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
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
