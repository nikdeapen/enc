use core::mem::MaybeUninit;

/// The data length [encode_blocks] and [encode_nonzero_blocks] need to encode any of it.
///
/// # Note
/// - No data has it without SIMD.
pub(crate) const MIN_BLOCKS_LEN: usize = usize::MAX;

/// The data length the decoders and validators of groups need to decode or check any of it.
///
/// # Note
/// - No data has it without SIMD.
pub(crate) const MIN_GROUPS_LEN: usize = usize::MAX;

/// Encodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn encode_blocks(
    _chars: &[u8; 85],
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Encodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn encode_nonzero_blocks(
    _chars: &[u8; 85],
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Decodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn decode_groups(
    _values: &[u8; 256],
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Decodes none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn decode_digit_groups(
    _values: &[u8; 256],
    _data: &[u8],
    _target: &mut [MaybeUninit<u8>],
) -> usize {
    0
}

/// Checks none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn valid_groups(_values: &[u8; 256], _data: &[u8]) -> Option<usize> {
    Some(0)
}

/// Checks none of the data on a target without SIMD.
#[inline(always)]
pub(crate) fn valid_digit_groups<const CANONICAL: bool>(
    _values: &[u8; 256],
    _data: &[u8],
) -> Option<usize> {
    Some(0)
}
