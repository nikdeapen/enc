use crate::Error;
use crate::Error::IntegerOverflow;
use alloc::vec::Vec;

/// The default implementation of the `decode_to_vec` function.
///
/// Grows the `target` by the length from `len_fn`, fills the new tail with `fill_fn`, & truncates the `target` to the filled length.
///
/// # Note
/// - The length from `len_fn` can be an upper bound, & the `fill_fn` returns the filled length.
/// - The `fill_fn` is given the length from `len_fn` so it does not have to compute it again.
/// - The `target` keeps its original length if `fill_fn` fails.
pub(crate) fn append_to_vec_with<LF, FF>(
    target: &mut Vec<u8>,
    len_fn: LF,
    fill_fn: FF,
) -> Result<usize, Error>
where
    LF: FnOnce() -> Result<usize, Error>,
    FF: FnOnce(usize, &mut [u8]) -> Result<usize, Error>,
{
    let original_len: usize = target.len();
    let max_len: usize = len_fn()?;
    let expanded_len: usize = original_len.checked_add(max_len).ok_or(IntegerOverflow)?;

    target.resize(expanded_len, 0u8);
    let result: Result<usize, Error> = fill_fn(max_len, &mut target[original_len..]);
    let filled_len: usize = result.as_ref().copied().unwrap_or(0);
    debug_assert!(filled_len <= max_len);
    target.truncate(original_len + filled_len);
    result
}
