use crate::hex::Hex;

/// Checks if the prefix of `data` is a valid, encoded byte in either case.
///
/// # Note
/// The `data` must not be empty and the first byte must be the `%` symbol.
#[inline(always)]
pub fn prefix_is_encoded(data: &[u8]) -> bool {
    debug_assert!(!data.is_empty());
    debug_assert_eq!(data[0], b'%');

    data.len() >= 3 && Hex::default().is_valid(&data[1..3])
}
