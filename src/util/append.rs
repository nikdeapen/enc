use crate::Error;
use alloc::vec::Vec;

/// The default implementation of the `decode_to_vec` function.
///
/// Grows the `target` by the length from `len_fn` and fills the new tail with `fill_fn`.
///
/// The `target` is then truncated to the filled length.
///
/// # Note
/// - The length from `len_fn` can be an upper bound, and the `fill_fn` returns the filled length.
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

    target.resize(original_len.saturating_add(max_len), 0u8);
    let mut guard: TruncateOnDrop = TruncateOnDrop {
        target,
        len: original_len,
    };
    let len: usize = fill_fn(&mut guard.target[original_len..])?;
    debug_assert!(len <= max_len);
    let len: usize = len.min(max_len);
    guard.len = original_len + len;
    Ok(len)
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
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn appends_the_filled_bytes() {
        let mut target: Vec<u8> = b"prefix".to_vec();
        let result: Result<usize, Error> = append_to_vec_with(
            &mut target,
            || Ok(4),
            |t: &mut [u8]| {
                t[..2].copy_from_slice(b"ok");
                Ok(2)
            },
        );
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(target, b"prefixok");
    }

    #[test]
    fn keeps_the_target_on_a_fill_error() {
        let mut target: Vec<u8> = b"prefix".to_vec();
        let result: Result<usize, Error> = append_to_vec_with(
            &mut target,
            || Ok(4),
            |t: &mut [u8]| {
                t.fill(b'x');
                Err(Error::InsufficientTargetSpace)
            },
        );
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
        assert_eq!(target, b"prefix");
    }

    #[test]
    fn keeps_the_target_on_a_len_error() {
        let mut target: Vec<u8> = b"prefix".to_vec();
        let result: Result<usize, Error> = append_to_vec_with(
            &mut target,
            || Err(Error::invalid_encoded_data()),
            |_: &mut [u8]| Ok(0),
        );
        assert!(
            matches!(result, Err(Error::InvalidEncodedData(_))),
            "result={result:?}"
        );
        assert_eq!(target, b"prefix");
    }

    #[test]
    fn keeps_the_target_on_a_fill_panic() {
        let mut target: Vec<u8> = b"prefix".to_vec();
        let panicked: bool = catch_unwind(AssertUnwindSafe(|| {
            append_to_vec_with(&mut target, || Ok(4), |_: &mut [u8]| panic!("fill"))
        }))
        .is_err();
        assert!(panicked);
        assert_eq!(target, b"prefix");
    }
}
