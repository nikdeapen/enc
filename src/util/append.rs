use crate::Error;
use crate::Error::IntegerOverflow;
use alloc::vec::Vec;

/// The default implementation of the `decode_to_vec` function.
///
/// Grows the `target` by the length from `len_fn`, fills the new tail with `fill_fn`, & truncates the `target` to the filled length.
///
/// # Note
/// - The length from `len_fn` can be an upper bound, & the `fill_fn` returns the filled length.
/// - The `target` keeps its original length if `fill_fn` fails or panics.
pub(crate) fn append_to_vec_with<LF, FF>(
    target: &mut Vec<u8>,
    len_fn: LF,
    fill_fn: FF,
) -> Result<usize, Error>
where
    LF: FnOnce() -> Result<usize, Error>,
    FF: FnOnce(&mut [u8]) -> Result<usize, Error>,
{
    let original_len: usize = target.len();
    let max_len: usize = len_fn()?;
    let expanded_len: usize = original_len.checked_add(max_len).ok_or(IntegerOverflow)?;

    target.resize(expanded_len, 0u8);
    let mut guard: TruncateOnDrop = TruncateOnDrop {
        target,
        len: original_len,
    };
    let result: Result<usize, Error> = fill_fn(&mut guard.target[original_len..]);
    let filled_len: usize = result.as_ref().copied().unwrap_or(0);
    debug_assert!(filled_len <= max_len);
    guard.len = original_len + filled_len.min(max_len);
    result
}

/// Truncates the `target` to the `len` when dropped, so a panic leaves the original length.
pub(crate) struct TruncateOnDrop<'a> {
    pub(crate) target: &'a mut Vec<u8>,
    pub(crate) len: usize,
}

impl Drop for TruncateOnDrop<'_> {
    fn drop(&mut self) {
        self.target.truncate(self.len);
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::util::append_to_vec_with;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn fn_append_to_vec_with() {
        let mut target: Vec<u8> = b"prefix".to_vec();
        let result: Result<usize, Error> = append_to_vec_with(
            &mut target,
            || Ok(4),
            |t| {
                t[..2].copy_from_slice(b"ok");
                Ok(2)
            },
        );
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(target, b"prefixok");

        let result: Result<usize, Error> = append_to_vec_with(
            &mut target,
            || Ok(4),
            |t| {
                t.fill(b'x');
                Err(Error::InsufficientTargetSpace)
            },
        );
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
        assert_eq!(target, b"prefixok");

        let result: Result<usize, Error> = append_to_vec_with(
            &mut target,
            || Err(Error::invalid_encoded_data()),
            |_| Ok(0),
        );
        assert!(
            matches!(result, Err(Error::InvalidEncodedData { .. })),
            "result={result:?}"
        );
        assert_eq!(target, b"prefixok");

        let result: Result<usize, Error> =
            append_to_vec_with(&mut target, || Ok(usize::MAX), |_| Ok(0));
        assert!(
            matches!(result, Err(Error::IntegerOverflow)),
            "result={result:?}"
        );
        assert_eq!(target, b"prefixok");

        let panicked: bool = catch_unwind(AssertUnwindSafe(|| {
            append_to_vec_with(&mut target, || Ok(4), |_| panic!("fill"))
        }))
        .is_err();
        assert!(panicked);
        assert_eq!(target, b"prefixok");
    }
}
