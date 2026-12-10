use crate::Decoder;

/// Responsible for decoding data in parts, for data that doesn't fit in memory.
///
/// # Parts
/// Each part is the start of the data that is left, as much of it as `decodable_len` gives, & the last part is the rest of the data.
///
/// The parts of valid data together decode the same as all the data at once.
///
/// # Note
/// - The formats of fixed blocks are incremental: hex, base-32, base-45, base-64, base-85 & percent.
/// - Like the other decoders, the parts are not validated, so invalid data decodes to unspecified bytes.
pub trait IncrementalDecoder: Decoder {
    /// Gets the length of the start of the `data` that decodes the same on its own as at the start of more data.
    ///
    /// # Note
    /// - The length is of whole blocks, so it is `0` for data shorter than a block.
    #[must_use]
    fn decodable_len(&self, data: &[u8]) -> usize;
}

impl<T: IncrementalDecoder + ?Sized> IncrementalDecoder for &T {
    fn decodable_len(&self, data: &[u8]) -> usize {
        (**self).decodable_len(data)
    }
}
