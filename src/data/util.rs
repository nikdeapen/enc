use crate::Encoder;
use crate::Error;
use alloc::string::String;

/// Appends the encoded `data` to the `target` string.
///
/// Returns the length of the encoded `data`.
///
/// # Safety
/// The encoded `data` must be a valid UTF-8 byte sequence.
pub(in crate::data) unsafe fn encode_to_string_unchecked<E>(
    encoder: &E,
    data: &[u8],
    target: &mut String,
) -> Result<usize, Error>
where
    E: Encoder,
{
    let encoded_len: usize = encoder.encode_to_vec(data, unsafe { target.as_mut_vec() })?;
    debug_assert!(core::str::from_utf8(&target.as_bytes()[(target.len() - encoded_len)..]).is_ok());
    Ok(encoded_len)
}
