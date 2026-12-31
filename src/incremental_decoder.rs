use crate::Decoder;
#[cfg(feature = "alloc")]
use alloc::boxed::Box;

/// Responsible for decoding data in parts, for data that doesn't fit in memory.
///
/// # Parts
/// Each part is the start of the data that is left, as much of it as `decodable_len` gives.
///
/// The last part is the rest of the data.
///
/// The parts of valid data together decode the same as all the data at once.
///
/// # Note
/// - Hex, base-32, base-45, base-64, base-85 and percent have fixed blocks, so they're incremental.
/// - Like the other decoders, the parts are not validated.
/// - Invalid data decodes to unspecified bytes.
///
/// # Examples
/// ```
/// use enc::IncrementalDecoder;
/// use enc::base_64::Base64;
///
/// let data: &[u8] = b"SGVsbG8sIFc=";
/// let len: usize = Base64::STANDARD.decodable_len(&data[..10]);
/// assert_eq!(len, 8);
///
/// let mut decoded: Vec<u8> = Base64::STANDARD.decode_as_vec(&data[..len])?;
/// decoded.extend(Base64::STANDARD.decode_as_vec(&data[len..])?);
/// assert_eq!(decoded, b"Hello, W");
/// # Ok::<(), enc::Error>(())
/// ```
pub trait IncrementalDecoder: Decoder {
    /// Gets the length of the start of the `data` that can be decoded on its own.
    ///
    /// That start decodes the same as it would at the start of more data.
    ///
    /// # Note
    /// - The length is of whole blocks, with the chars around them that decoding skips.
    /// - Skipped chars at the start count even without a whole block. (ex: the `<~` of Ascii85)
    #[must_use]
    fn decodable_len(&self, data: &[u8]) -> usize;
}

impl<T: IncrementalDecoder + ?Sized> IncrementalDecoder for &T {
    fn decodable_len(&self, data: &[u8]) -> usize {
        (**self).decodable_len(data)
    }
}

impl<T: IncrementalDecoder + ?Sized> IncrementalDecoder for &mut T {
    fn decodable_len(&self, data: &[u8]) -> usize {
        (**self).decodable_len(data)
    }
}

#[cfg(feature = "alloc")]
impl<T: IncrementalDecoder + ?Sized> IncrementalDecoder for Box<T> {
    fn decodable_len(&self, data: &[u8]) -> usize {
        (**self).decodable_len(data)
    }
}
