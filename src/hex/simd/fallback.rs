use core::mem::MaybeUninit;

/// Encodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn encode_blocks(
    _chars: &[u8; 16],
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Decodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn decode_blocks(_data: &[u8], _target: &mut [MaybeUninit<u8>]) -> usize {
    0
}
