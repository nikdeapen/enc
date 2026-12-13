use crate::Error;

/// A value that can decode itself from a slice.
///
/// # Examples
/// ```
/// use enc::DecodeFromSlice;
/// use enc::var_int::VarInt32;
///
/// let value: VarInt32 = VarInt32::decode_from_slice(b"\xAC\x02")?;
/// assert_eq!(value.value(), 300);
///
/// // The value must fill the slice.
/// assert!(VarInt32::decode_from_slice(b"\xAC\x02\x00").is_err());
/// # Ok::<(), enc::Error>(())
/// ```
pub trait DecodeFromSlice: Sized {
    /// Decodes a value from the `data` slice.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// # Note
    /// - The `data` slice must contain only the encoded value.
    fn decode_from_slice(data: &[u8]) -> Result<Self, Error>;
}
