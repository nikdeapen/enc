use crate::base_32::Base32;
use core::mem::MaybeUninit;

/// Encodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn encode_blocks(
    _base_32: &Base32,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Decodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn decode_blocks(
    _base_32: &Base32,
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Checks none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn valid_blocks(_base_32: &Base32, _data: &[u8]) -> Option<usize> {
    Some(0)
}

/// Checks none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn canonical_blocks(_base_32: &Base32, _data: &[u8]) -> Option<usize> {
    Some(0)
}
