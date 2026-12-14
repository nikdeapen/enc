use core::mem::MaybeUninit;

/// The length of the data that `encode_pairs` needs to encode any of it.
///
/// No data has it without SIMD.
pub(crate) const MIN_PAIRS_LEN: usize = usize::MAX;

/// The length of the data that `decode_groups` needs to decode any of it.
///
/// No data has it without SIMD.
pub(crate) const MIN_GROUPS_LEN: usize = usize::MAX;

/// The length of the data that `valid_groups` needs to check any of it.
///
/// No data has it without SIMD.
pub(crate) const MIN_VALID_LEN: usize = usize::MAX;

/// Encodes none of the `data`, since the target has no SIMD encoder.
///
/// Returns the number of `data` bytes encoded. (always `0`)
#[inline(always)]
pub(crate) fn encode_pairs(_data: &[u8], _target: &mut [MaybeUninit<u8>]) -> usize {
    0
}

/// Decodes none of the `data`, since the target has no SIMD decoder.
///
/// Returns the number of `data` chars decoded. (always `0`)
#[inline(always)]
pub(crate) fn decode_groups(_data: &[u8], _target: &mut [MaybeUninit<u8>]) -> usize {
    0
}

/// Checks none of the `data`, since the target has no SIMD validator.
///
/// Returns the number of `data` chars checked. (always `Some(0)`)
#[inline(always)]
pub(crate) fn valid_groups(_data: &[u8]) -> Option<usize> {
    Some(0)
}
