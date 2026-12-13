use crate::percent::Percent;
use core::mem::MaybeUninit;

/// The length of the data from which `count_blocks` & `encode_blocks` are faster than the scalar code, which no data has without SIMD.
pub(crate) const MIN_ENCODE_LEN: usize = usize::MAX;

/// The length of the data from which `count_escape_blocks` & `decode_blocks` are faster than the scalar code, which no data has without SIMD.
pub(crate) const MIN_DECODE_LEN: usize = usize::MAX;

/// Counts none of the `data`, since the target has no SIMD counter.
///
/// Returns the number of `data` bytes counted & the number of them that need encoding. (always `0`)
#[inline(always)]
pub(crate) fn count_blocks(_percent: &Percent, _data: &[u8]) -> (usize, usize) {
    (0, 0)
}

/// Encodes none of the `data`, since the target has no SIMD encoder.
///
/// Returns the number of `data` bytes encoded & the number of `target` bytes written. (always `0`)
#[inline(always)]
pub(crate) fn encode_blocks(
    _percent: &Percent,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    (0, 0)
}

/// Counts none of the escapes in the `data`, since the target has no SIMD counter.
///
/// Returns the number of `data` bytes counted & the number of escapes that start in them. (always `0`)
#[inline(always)]
pub(crate) fn count_escape_blocks(_data: &[u8]) -> (usize, usize) {
    (0, 0)
}

/// Decodes none of the `data`, since the target has no SIMD decoder.
///
/// Returns the number of `data` bytes decoded & the number of `target` bytes written. (always `0`)
#[inline(always)]
pub(crate) fn decode_blocks(
    _percent: &Percent,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    (0, 0)
}

/// Checks none of the `data`, since the target has no SIMD validator.
///
/// Returns the number of `data` bytes checked. (always `Some(0)`)
#[inline(always)]
pub(crate) fn valid_blocks(_percent: &Percent, _data: &[u8]) -> Option<usize> {
    Some(0)
}

/// Checks none of the `data`, since the target has no SIMD validator.
///
/// Returns the number of `data` bytes checked. (always `Some(0)`)
#[inline(always)]
pub(crate) fn canonical_blocks(_percent: &Percent, _data: &[u8]) -> Option<usize> {
    Some(0)
}
