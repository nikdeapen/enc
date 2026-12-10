use crate::Error;

/// A value with an encoded length.
///
/// # Safety
/// - `EncodeToSlice::encode_to_slice_unchecked` writes this many bytes without bounds checks, so a shorter length lets it write out of bounds.
/// - `EncodeToSlice::append_to_vec` encodes into this many bytes of uninitialized memory, so a longer length leaves uninitialized bytes in the vec.
/// - So the impl gives the exact encoded length, & the same length for an unchanged value.
/// - An `EncodeToSlice` impl of the same type meets the requirements of `encode_to_slice_unchecked`.
pub unsafe trait EncodedLen {
    /// Gets the length of the encoded value.
    ///
    /// # Errors
    /// - `InvalidValue` if the value can't be encoded.
    /// - `IntegerOverflow` if the length doesn't fit in a `usize`.
    fn encoded_len(&self) -> Result<usize, Error>;
}
