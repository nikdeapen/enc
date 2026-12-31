use crate::Error;
use crate::Error::InsufficientTargetSpace;
use crate::util::radix::{INVALID_DIGIT, decode_radix, encode_radix, scaled_len};
use crate::util::{as_uninit, invalid_char};
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::mem::MaybeUninit;

/// Responsible for the coding the radix formats share, with the chars of a config and their values.
///
/// # Note
/// - A char is valid exactly when it has a value.
/// - For speed, the formats only check the chars themselves.
#[derive(Copy, Clone, Debug)]
pub(crate) struct RadixCoder<const RADIX: usize> {
    chars: &'static [u8; RADIX],
    values: &'static [u8; 256],
}

impl<const RADIX: usize> RadixCoder<RADIX> {
    //! Constants
    //!
    //! - Each ratio is a fraction less than 1% over the ratio of the logs of the radixes.
    //! - Being over the exact ratio, it bounds the lengths.

    /// The digits per byte, over `log(256) / log(RADIX)`.
    const DIGITS_PER_BYTE: (usize, usize) = match RADIX {
        36 => (155, 100),
        58 => (137, 100),
        62 => (135, 100),
        _ => panic!("the radix has no ratios"),
    };

    /// The bytes per digit, over `log(RADIX) / log(256)`.
    const BYTES_PER_DIGIT: (usize, usize) = match RADIX {
        36 => (647, 1000),
        58 => (733, 1000),
        62 => (745, 1000),
        _ => panic!("the radix has no ratios"),
    };
}

impl<const RADIX: usize> RadixCoder<RADIX> {
    //! Construction

    /// Creates a radix coder with the `chars` and their `values`.
    ///
    /// The `values` are indexed by char, with `INVALID_DIGIT` for the other bytes.
    #[inline(always)]
    pub(crate) const fn new(chars: &'static [u8; RADIX], values: &'static [u8; 256]) -> Self {
        Self { chars, values }
    }
}

impl<const RADIX: usize> RadixCoder<RADIX> {
    //! Lengths

    /// Gets an upper bound of the number of digits of `len` bytes, or `usize::MAX` if it overflows.
    #[inline(always)]
    pub(crate) const fn max_digits(len: usize) -> usize {
        let (numerator, denominator): (usize, usize) = Self::DIGITS_PER_BYTE;
        scaled_len(len, numerator, denominator)
    }

    /// Gets an upper bound of the number of bytes of `len` digits.
    #[inline(always)]
    const fn max_bytes(len: usize) -> usize {
        let (numerator, denominator): (usize, usize) = Self::BYTES_PER_DIGIT;
        scaled_len(len, numerator, denominator)
    }
}

impl<const RADIX: usize> RadixCoder<RADIX> {
    //! Encoding

    /// Gets an upper bound of the length of the encoded `data`, or `usize::MAX` if it overflows.
    #[inline(always)]
    pub(crate) fn encoded_len(&self, data: &[u8]) -> usize {
        let zeros: usize = data.iter().take_while(|b| **b == 0).count();
        zeros.saturating_add(Self::max_digits(data.len() - zeros))
    }

    /// Encodes the `data` into the `target` slice.
    ///
    /// Returns the length of the encoded `data`.
    #[inline(always)]
    pub(crate) fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        // SAFETY: The encoding only writes initialized bytes.
        let target: &mut [MaybeUninit<u8>] = unsafe { as_uninit(target) };
        encode_radix(self.chars, data, target).ok_or(InsufficientTargetSpace)
    }

    /// Appends the encoded `data` to the `target` vec.
    ///
    /// Returns the length of the encoded `data`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    pub(crate) fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        let max_len: usize = self.encoded_len(data);
        target.reserve(max_len);
        let tail: &mut [MaybeUninit<u8>] = &mut target.spare_capacity_mut()[..max_len];
        // The tail holds the upper bound of the length, so the encoding always has room.
        let result: Option<usize> = encode_radix(self.chars, data, tail);
        debug_assert!(result.is_some());
        let encoded_len: usize = result.unwrap_or(0);
        // SAFETY: The encoding wrote the first `encoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
        encoded_len
    }

    /// Encodes the `data` as a vec.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    pub(crate) fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        let mut vec: Vec<u8> = Vec::default();
        self.encode_to_vec(data, &mut vec);
        vec
    }
}

impl<const RADIX: usize> RadixCoder<RADIX> {
    //! Decoding

    /// Gets an upper bound of the length of the decoded `data`.
    #[inline(always)]
    pub(crate) fn decoded_len(&self, data: &[u8]) -> usize {
        let zeros: usize = data.iter().take_while(|c| **c == self.zero_char()).count();
        zeros + Self::max_bytes(data.len() - zeros)
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    #[inline(always)]
    pub(crate) fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        // SAFETY: The decoding only writes initialized bytes.
        let target: &mut [MaybeUninit<u8>] = unsafe { as_uninit(target) };
        decode_radix::<RADIX>(self.values, self.zero_char(), data, target)
            .ok_or(InsufficientTargetSpace)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    pub(crate) fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        let max_len: usize = self.decoded_len(data);
        target.reserve(max_len);
        let tail: &mut [MaybeUninit<u8>] = &mut target.spare_capacity_mut()[..max_len];
        // The tail holds the upper bound of the length, so the decoding always has room.
        let result: Option<usize> =
            decode_radix::<RADIX>(self.values, self.zero_char(), data, tail);
        debug_assert!(result.is_some());
        let decoded_len: usize = result.unwrap_or(0);
        // SAFETY: The decoding wrote the first `decoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        decoded_len
    }

    /// Decodes the `data` as a vec.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    pub(crate) fn decode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        let mut vec: Vec<u8> = Vec::default();
        self.decode_to_vec(data, &mut vec);
        vec
    }

    /// Gets the char of the `0` digit, which encodes a leading zero byte.
    #[inline(always)]
    fn zero_char(&self) -> u8 {
        self.chars[0]
    }
}

impl<const RADIX: usize> RadixCoder<RADIX> {
    //! Validation

    /// Creates the error for the first char of the invalid `data` without a value.
    #[cold]
    #[inline(never)]
    pub(crate) fn invalid_error(&self, data: &[u8]) -> Error {
        let index: Option<usize> = data
            .iter()
            .position(|c| self.values[*c as usize] == INVALID_DIGIT);
        debug_assert!(index.is_some(), "valid data has no error");
        index.map_or_else(Error::invalid_encoded_data, |index| {
            invalid_char(data, index)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_the_number_of_digits() {
        check_max_digits::<36>();
        check_max_digits::<58>();
        check_max_digits::<62>();
    }

    /// Checks that [RadixCoder::max_digits] is an upper bound.
    ///
    /// # Note
    /// - A byte holds `log(256) / log(RADIX)` digits.
    fn check_max_digits<const RADIX: usize>() {
        let digits_per_byte: f64 = 256f64.log(RADIX as f64);
        for len in 0..=10_000 {
            let digits: usize = (len as f64 * digits_per_byte).ceil() as usize;
            let max_digits: usize = RadixCoder::<RADIX>::max_digits(len);
            assert!(max_digits >= digits, "radix={RADIX} len={len}");
        }
        let max_digits: usize = RadixCoder::<RADIX>::max_digits(usize::MAX);
        assert_eq!(max_digits, usize::MAX, "radix={RADIX}");
    }

    #[test]
    fn bounds_the_number_of_bytes() {
        check_max_bytes::<36>();
        check_max_bytes::<58>();
        check_max_bytes::<62>();
    }

    /// Checks that [RadixCoder::max_bytes] is an upper bound.
    ///
    /// # Note
    /// - A digit holds `log(RADIX) / log(256)` bytes.
    fn check_max_bytes<const RADIX: usize>() {
        let bytes_per_digit: f64 = (RADIX as f64).log(256.0);
        for len in 0..=10_000 {
            let bytes: usize = (len as f64 * bytes_per_digit).ceil() as usize;
            let max_bytes: usize = RadixCoder::<RADIX>::max_bytes(len);
            assert!(max_bytes >= bytes, "radix={RADIX} len={len}");
        }
        let (numerator, denominator): (usize, usize) = RadixCoder::<RADIX>::BYTES_PER_DIGIT;
        for len in [5_900_000, u32::MAX as usize, usize::MAX] {
            let exact: u128 = (len as u128 * numerator as u128).div_ceil(denominator as u128);
            let max_bytes: usize = RadixCoder::<RADIX>::max_bytes(len);
            assert_eq!(max_bytes as u128, exact, "radix={RADIX} len={len}");
        }
    }
}
