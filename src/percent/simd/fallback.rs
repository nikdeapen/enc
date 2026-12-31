use crate::percent::Percent;
use core::mem::MaybeUninit;

/// The data length from which [count_blocks] and [encode_blocks] beat the scalar code.
///
/// # Note
/// - No data is this long without SIMD.
pub(crate) const MIN_ENCODE_LEN: usize = usize::MAX;

/// The data length from which [count_escape_blocks] and [decode_blocks] beat the scalar code.
///
/// # Note
/// - No data is this long without SIMD.
pub(crate) const MIN_DECODE_LEN: usize = usize::MAX;

/// Counts none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn count_blocks(_percent: &Percent, _data: &[u8]) -> (usize, usize) {
    (0, 0)
}

/// Encodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn encode_blocks(
    _percent: &Percent,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    (0, 0)
}

/// Counts none of the escapes in the data on a target without SIMD.
#[inline(always)]
pub(crate) fn count_escape_blocks(_data: &[u8]) -> (usize, usize) {
    (0, 0)
}

/// Decodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn decode_blocks(
    _percent: &Percent,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    (0, 0)
}

/// Checks none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn valid_blocks(_percent: &Percent, _data: &[u8]) -> Option<usize> {
    Some(0)
}

/// Checks none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn canonical_blocks(_percent: &Percent, _data: &[u8]) -> Option<usize> {
    Some(0)
}
