use crate::base_32::Base32;
use core::mem::MaybeUninit;

/// Encodes none of the `data`, since the target has no SIMD encoder.
///
/// Returns the number of `data` bytes encoded. (always `0`)
#[inline(always)]
pub(crate) fn encode_blocks(
    _base_32: &Base32,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Decodes none of the `data`, since the target has no SIMD decoder.
///
/// Returns the number of `data` bytes decoded. (always `0`)
#[inline(always)]
pub(crate) fn decode_blocks(
    _base_32: &Base32,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Checks none of the `data`, since the target has no SIMD validator.
///
/// Returns the number of `data` bytes checked. (always `Some(0)`)
#[inline(always)]
pub(crate) fn valid_blocks(_base_32: &Base32, _data: &[u8]) -> Option<usize> {
    Some(0)
}

/// Checks none of the `data`, since the target has no SIMD validator.
///
/// Returns the number of `data` bytes checked. (always `Some(0)`)
#[inline(always)]
pub(crate) fn canonical_blocks(_base_32: &Base32, _data: &[u8]) -> Option<usize> {
    Some(0)
}
