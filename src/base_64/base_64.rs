use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::IncrementalEncoder;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_64::decode::{SHIFTS, decode, decoded_len};
use crate::base_64::encode::{CHARS, encode, unpadded_len};
use crate::base_64::validate::is_chars;
use crate::util::{
    as_uninit, invalid_at, invalid_char, invalid_len, misplaced_padding, set_unused_bits,
};
use crate::{Decoder, Encoder, Error, IncrementalDecoder, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Arguments, Debug, Formatter};

/// Responsible for encoding, decoding and validating base-64 data.
///
/// # Config
/// The 63rd and 64th chars and the padding char are configurable.
///
/// The other 62 chars are the letters and digits.
///
/// # Padding
/// Encoding pads the data if the config has a padding char.
///
/// With a padding char, decoding and `is_valid` accept data with or without the padding.
///
/// The `is_canonical` check requires it.
///
/// Without one, any padding is invalid.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::base_64::Base64;
///
/// assert_eq!(Base64::STANDARD.encode_as_string(b"\xFB\xFF"), "+/8=");
/// assert_eq!(Base64::URL_SAFE.encode_as_string(b"\xFB\xFF"), "-_8");
///
/// let custom: Base64 = Base64::new(b'.', b'_', None).unwrap();
/// assert_eq!(custom.encode_as_string(b"\xFB\xFF"), "._8");
///
/// // The padding is optional when decoding.
/// assert_eq!(Base64::STANDARD.decode_as_vec("+/8")?, b"\xFB\xFF");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Base64 {
    c63: u8,
    c64: u8,
    padding: Option<u8>,
}

impl Base64 {
    //! Constants

    /// The standard config from RFC 4648. (the default)
    pub const STANDARD: Self = Self {
        c63: b'+',
        c64: b'/',
        padding: Some(b'='),
    };

    /// The URL-safe config from RFC 4648, without padding.
    pub const URL_SAFE: Self = Self {
        c63: b'-',
        c64: b'_',
        padding: None,
    };
}

impl Base64 {
    //! Construction

    /// Creates a base-64 config with the `c63` and `c64` chars and the optional `padding` char.
    ///
    /// Returns `None` if the chars are not distinct ASCII punctuation.
    #[must_use]
    pub const fn new(c63: u8, c64: u8, padding: Option<u8>) -> Option<Self> {
        let valid_padding: bool = match padding {
            Some(padding) => padding.is_ascii_punctuation() && padding != c63 && padding != c64,
            None => true,
        };
        if c63.is_ascii_punctuation() && c64.is_ascii_punctuation() && c63 != c64 && valid_padding {
            Some(Self { c63, c64, padding })
        } else {
            None
        }
    }

    /// Creates a copy of this config without padding.
    #[must_use]
    pub const fn without_padding(self) -> Self {
        Self {
            c63: self.c63,
            c64: self.c64,
            padding: None,
        }
    }

    /// Creates a copy of this config with the `padding` char.
    ///
    /// Returns `None` if the `padding` is not ASCII punctuation distinct from `c63` and `c64`.
    #[must_use]
    pub const fn with_padding(self, padding: u8) -> Option<Self> {
        Self::new(self.c63, self.c64, Some(padding))
    }
}

impl Default for Base64 {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Base64 {
    //! Properties

    /// Gets the 63rd char.
    #[must_use]
    pub const fn c63(&self) -> u8 {
        self.c63
    }

    /// Gets the 64th char.
    #[must_use]
    pub const fn c64(&self) -> u8 {
        self.c64
    }

    /// Gets the padding char.
    #[must_use]
    pub const fn padding(&self) -> Option<u8> {
        self.padding
    }
}

impl Base64 {
    //! Chars

    /// Gets the 64 chars, indexed by value.
    #[inline(always)]
    pub(crate) const fn chars(&self) -> [u8; 64] {
        let mut chars: [u8; 64] = CHARS;
        chars[62] = self.c63;
        chars[63] = self.c64;
        chars
    }

    /// Decodes the char `c` as a 6-bit value.
    ///
    /// # Note
    /// - An invalid char decodes to an unspecified value without a panic.
    /// - The SIMD decoders compute the same value, so invalid data decodes the same everywhere.
    #[inline(always)]
    pub(crate) const fn decode_char(&self, c: u8) -> u8 {
        let value: u8 = c.wrapping_add(SHIFTS[(c >> 4) as usize]) & 0x3F;
        let c63: u8 = ((c == self.c63) as u8).wrapping_neg();
        let c64: u8 = ((c == self.c64) as u8).wrapping_neg();
        (value & !(c63 | c64)) | (c63 & 62) | (c64 & 63)
    }

    /// Checks if this config has the same 64 chars as the `other` config.
    #[inline(always)]
    pub(crate) const fn is_same_chars_as(&self, other: &Self) -> bool {
        self.c63 == other.c63 && self.c64 == other.c64
    }

    /// Checks if `c` is one of the 64 chars.
    #[inline(always)]
    pub(crate) const fn is_char(&self, c: u8) -> bool {
        (c.wrapping_sub(b'0') < 10)
            | ((c | 0x20).wrapping_sub(b'a') < 26)
            | (c == self.c63)
            | (c == self.c64)
    }

    /// Removes up to 2 padding chars from the end of the `data`.
    #[inline(always)]
    fn unpadded<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        match (self.padding, data) {
            (Some(p), [rest @ .., a, b]) if *a == p && *b == p => rest,
            (Some(p), [rest @ .., a]) if *a == p => rest,
            _ => data,
        }
    }
}

impl Base64 {
    //! Encoding

    /// Gets the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        if self.padding.is_some() {
            len.div_ceil(3).saturating_mul(4)
        } else {
            unpadded_len(len)
        }
    }

    /// Gets the length of the encoded `data`.
    #[must_use]
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        self.encoded_len_for(data.as_ref().len())
    }

    /// Encodes the `data` into the `target` slice.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the encoded length.
    pub fn encode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        let encoded_len: usize = self.encoded_len(data);
        let Some(target): Option<&mut [u8]> = target.get_mut(..encoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The encoding only writes initialized bytes.
        encode(self, data, unsafe { as_uninit(target) });
        Ok(encoded_len)
    }

    /// Appends the encoded `data` to the `target` vec.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let data: &[u8] = data.as_ref();
        let encoded_len: usize = self.encoded_len(data);
        target.reserve(encoded_len);
        self.encode_to_spare(data, encoded_len, target);
        encoded_len
    }

    /// Encodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let encoded_len: usize = self.encoded_len(data);
        let mut vec: Vec<u8> = Vec::with_capacity(encoded_len);
        self.encode_to_spare(data, encoded_len, &mut vec);
        vec
    }

    /// Encodes the `data` into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the `encoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn encode_to_spare(&self, data: &[u8], encoded_len: usize, target: &mut Vec<u8>) {
        encode(self, data, &mut target.spare_capacity_mut()[..encoded_len]);
        // SAFETY: The encoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The chars and the padding of a config are ASCII.
        // So the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The chars and the padding of a config are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Base64 {
    //! Decoding

    /// Gets the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1 more than a multiple of 4.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        self.unpadded_decoded_len(self.unpadded(data.as_ref()))
    }

    /// Gets the length of the decoded unpadded `data`.
    #[inline(always)]
    fn unpadded_decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        match data.len() % 4 {
            1 => Err(self.invalid_len_error(data.len())),
            _ => Ok(decoded_len(data.len())),
        }
    }

    /// Creates the error for unpadded data with the invalid `len`.
    #[cold]
    #[inline(never)]
    fn invalid_len_error(&self, len: usize) -> Error {
        let rule: Arguments = format_args!("can't be 1 more than a multiple of 4");
        invalid_len("chars", len, rule)
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1 more than a multiple of 4.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = self.unpadded(data.as_ref());
        let decoded_len: usize = self.unpadded_decoded_len(data)?;
        let Some(target): Option<&mut [u8]> = target.get_mut(..decoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        decode(self, data, unsafe { as_uninit(target) });
        Ok(decoded_len)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1 more than a multiple of 4.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let data: &[u8] = self.unpadded(data.as_ref());
        let decoded_len: usize = self.unpadded_decoded_len(data)?;
        target.reserve(decoded_len);
        self.decode_to_spare(data, decoded_len, target);
        Ok(decoded_len)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1 more than a multiple of 4.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = self.unpadded(data.as_ref());
        let decoded_len: usize = self.unpadded_decoded_len(data)?;
        let mut vec: Vec<u8> = Vec::with_capacity(decoded_len);
        self.decode_to_spare(data, decoded_len, &mut vec);
        Ok(vec)
    }

    /// Decodes the unpadded `data` into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the `decoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(&self, data: &[u8], decoded_len: usize, target: &mut Vec<u8>) {
        decode(self, data, &mut target.spare_capacity_mut()[..decoded_len]);
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
    }
}

impl Base64 {
    //! Validation

    /// Checks if the `data` is valid.
    ///
    /// Valid data is chars of this config, with or without the padding.
    ///
    /// # Note
    /// - Padded data must have a length that is a multiple of 4.
    /// - The unused bits of the last char can be set. (see `is_canonical`)
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        let unpadded: &[u8] = self.unpadded(data);
        (unpadded.len() == data.len() || data.len().is_multiple_of(4))
            && unpadded.len() % 4 != 1
            && is_chars(self, unpadded)
    }

    /// Checks if the `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// With `alloc` enabled, the error names the first invalid char or the length.
    pub fn validate(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(self.invalid_error(data))
        }
    }

    /// Checks if the `data` is canonical.
    ///
    /// Canonical data is valid, padded like this config and has no unused bits set.
    ///
    /// It is exactly what the encoding produces, so it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        let unpadded: &[u8] = self.unpadded(data);
        (self.padding.is_none() || data.len().is_multiple_of(4))
            && unpadded.len() % 4 != 1
            && self.is_unused_bits_unset(unpadded)
            && is_chars(self, unpadded)
    }

    /// Checks if the `data` is canonical, like `is_canonical`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` isn't canonical.
    ///
    /// With `alloc` enabled, the error has the reason of `validate`.
    /// Or else it names the missing padding or the unused bits of the last char.
    pub fn validate_canonical(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_canonical(data) {
            Ok(())
        } else {
            Err(self.non_canonical_error(data))
        }
    }

    /// Creates a decoder that checks the data with `validate` before decoding it.
    #[must_use]
    pub const fn validated(self) -> Validated<Self> {
        Validated::new(self)
    }

    /// Creates the error for the `data` that isn't canonical.
    ///
    /// It has the reason the `data` is invalid.
    /// Or else it names the missing padding or the unused bits of the last char.
    #[cold]
    #[inline(never)]
    fn non_canonical_error(&self, data: &[u8]) -> Error {
        if self.is_valid(data) {
            self.padding_or_unused_bits_error(data)
        } else {
            self.invalid_error(data)
        }
    }

    /// Creates the error for the `data` that isn't canonical.
    ///
    /// It names the missing padding, or else the unused bits of the last char.
    ///
    /// # Note
    /// - The `data` must be valid.
    fn padding_or_unused_bits_error(&self, data: &[u8]) -> Error {
        let unpadded: &[u8] = self.unpadded(data);
        if self.padding.is_some() && !data.len().is_multiple_of(4) {
            invalid_at(None, "not canonical: the padding is missing")
        } else {
            debug_assert!(!self.is_unused_bits_unset(unpadded));
            match unpadded.len().checked_sub(1) {
                Some(index) => set_unused_bits(data, index),
                None => Error::invalid_encoded_data(),
            }
        }
    }

    /// Creates the error for the invalid `data`.
    ///
    /// It names the first invalid char or misplaced padding.
    /// Or else it names the length with or without the padding.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        let unpadded: &[u8] = self.unpadded(data);
        if let Some(index) = unpadded.iter().position(|c| !self.is_char(*c)) {
            match self.padding {
                Some(padding) if data[index] == padding => misplaced_padding(data, index),
                _ => invalid_char(data, index),
            }
        } else if unpadded.len() != data.len() && !data.len().is_multiple_of(4) {
            let rule: Arguments = format_args!("must be a multiple of 4");
            invalid_len("chars with padding", data.len(), rule)
        } else {
            self.invalid_len_error(unpadded.len())
        }
    }

    /// Checks if the unused bits of the last char of the `data` are unset.
    ///
    /// # Note
    /// - The `data` must be valid and unpadded.
    #[inline(always)]
    fn is_unused_bits_unset(&self, data: &[u8]) -> bool {
        // 2 chars hold 12 bits for 1 byte, and 3 chars hold 18 bits for 2 bytes.
        let unused: u8 = match data.len() % 4 {
            2 => 0x0F,
            3 => 0x03,
            _ => 0x00,
        };
        data.last()
            .is_none_or(|c| self.decode_char(*c) & unused == 0)
    }
}

impl Encoder for Base64 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base64::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base64::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base64::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base64::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base64 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base64::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base64::encode_as_string(self, data)
    }
}

impl Decoder for Base64 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Base64::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base64::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base64::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base64::decode_as_vec(self, data)
    }
}

impl Validator for Base64 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base64::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base64::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base64::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base64::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl IncrementalEncoder for Base64 {
    fn block_len(&self) -> usize {
        3
    }
}

impl IncrementalDecoder for Base64 {
    fn decodable_len(&self, data: &[u8]) -> usize {
        data.len() / 4 * 4
    }
}

impl Debug for Base64 {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Base64")
            .field("c63", &(self.c63 as char))
            .field("c64", &(self.c64 as char))
            .field("padding", &self.padding.map(|p| p as char))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gets the length of `len` bytes encoded with the `base_64` config.
    ///
    /// It is capped at `usize::MAX` instead of overflowing.
    fn expected_encoded_len(base_64: &Base64, len: usize) -> usize {
        let expected: u128 = match base_64.padding() {
            Some(_) => (len as u128).div_ceil(3) * 4,
            None => (len as u128 * 4).div_ceil(3),
        };
        expected.min(usize::MAX as u128) as usize
    }

    #[test]
    fn accepts_only_distinct_ascii_punctuation() {
        #[allow(clippy::type_complexity)]
        let test_cases: &[((u8, u8, Option<u8>), bool)] = &[
            ((b'+', b'/', Some(b'=')), true),
            ((b'-', b'_', None), true),
            ((b'!', b'@', Some(b'#')), true),
            // The 63rd and 64th chars must be distinct ASCII punctuation.
            ((b'+', b'+', None), false),
            ((b'a', b'/', None), false),
            ((b'+', b'9', None), false),
            ((0x80, b'/', None), false),
            // The padding must be ASCII punctuation and differ from both.
            ((b'+', b'/', Some(b'+')), false),
            ((b'+', b'/', Some(b'/')), false),
            ((b'+', b'/', Some(b'A')), false),
        ];
        for ((c63, c64, padding), expected) in test_cases {
            let result: Option<Base64> = Base64::new(*c63, *c64, *padding);
            assert_eq!(
                result.is_some(),
                *expected,
                "c63={c63} c64={c64} padding={padding:?}"
            );
        }
    }

    #[test]
    fn builds_each_constant_and_changes_the_padding() {
        assert_eq!(Base64::new(b'+', b'/', Some(b'=')), Some(Base64::STANDARD));
        assert_eq!(Base64::new(b'-', b'_', None), Some(Base64::URL_SAFE));
        assert_eq!(Base64::default(), Base64::STANDARD);
        assert_eq!(
            Base64::STANDARD.without_padding(),
            Base64::new(b'+', b'/', None).expect("the config is valid")
        );
        assert_eq!(
            Base64::URL_SAFE.with_padding(b'='),
            Base64::new(b'-', b'_', Some(b'='))
        );
        assert_eq!(Base64::STANDARD.with_padding(b'+'), None);
        assert_eq!(Base64::STANDARD.c63(), b'+');
        assert_eq!(Base64::STANDARD.c64(), b'/');
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_ascii_with_every_config() {
        // Every config that [Base64::new] accepts must encode as ASCII.
        // The `unsafe` of [Base64::encode_as_string] relies on it.
        let data: Vec<u8> = (0u8..=255).collect();
        for c63 in 0u8..=255 {
            for c64 in 0u8..=255 {
                for padding in [None, Some(b'=')] {
                    if let Some(base_64) = Base64::new(c63, c64, padding) {
                        let encoded: String = base_64.encode_as_string(&data);
                        assert!(
                            encoded.is_ascii(),
                            "c63={c63:#04X} c64={c64:#04X} padding={padding:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = Base64::STANDARD.encoded_len_for(1);
        assert_eq!(LEN, 4);

        for len in (0..=20).chain([
            isize::MAX as usize,
            usize::MAX / 2 + 1,
            usize::MAX - 1,
            usize::MAX,
        ]) {
            for base_64 in [Base64::STANDARD, Base64::URL_SAFE] {
                let expected: usize = expected_encoded_len(&base_64, len);
                assert_eq!(
                    base_64.encoded_len_for(len),
                    expected,
                    "base_64={base_64:?} len={len}"
                );
            }
        }
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
        for len in 0..=20 {
            let data: Vec<u8> = vec![0xA5; len];
            for base_64 in [Base64::STANDARD, Base64::URL_SAFE] {
                let encoded_len: usize = base_64.encoded_len(&data);
                let mut target: Vec<u8> = vec![0; encoded_len];
                assert_eq!(
                    base_64
                        .encode_to_slice(&data, &mut target)
                        .expect("the target is long enough"),
                    encoded_len,
                    "base_64={base_64:?} len={len}"
                );
                assert_eq!(
                    base_64.decoded_len(&target).expect("the data is valid"),
                    len,
                    "base_64={base_64:?} len={len}"
                );
            }
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 6] = [0xA5; 6];
        assert_eq!(
            Base64::STANDARD
                .encode_to_slice(b"\xFF", &mut target)
                .expect("the target is long enough"),
            4
        );
        assert_eq!(&target, b"/w==\xA5\xA5");

        let result: Result<usize, Error> =
            Base64::STANDARD.encode_to_slice(b"\xFF\xFF\xFF\xFF", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            Base64::STANDARD
                .decode_to_slice("//8=", &mut target)
                .expect("the data is valid"),
            2
        );
        assert_eq!(&target, b"\xFF\xFF\xA5");
    }

    #[test]
    fn rejects_an_invalid_len_and_a_short_target() {
        let mut target: [u8; 3] = [0xA5; 3];
        let test_cases: &[&str] = &["A", "AAAAA", "A=", "AAAAA=="];
        for data in test_cases {
            let result: Result<usize, Error> = Base64::STANDARD.decode_to_slice(data, &mut target);
            assert!(
                matches!(result, Err(Error::InvalidEncodedData(_))),
                "data={data}"
            );
        }

        let result: Result<usize, Error> = Base64::STANDARD.decode_to_slice("AAAAAA", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool, bool)] = &[
            // (data, is_valid, standard is_canonical, standard unpadded is_canonical)
            ("", true, true, true),
            ("A", false, false, false),
            ("AA", true, false, true),
            ("AAA", true, false, true),
            ("AAAA", true, true, true),
            ("AA==", true, true, false),
            ("AAA=", true, true, false),
            ("AA=", false, false, false),
            ("A===", false, false, false),
            ("AA=A", false, false, false),
            ("====", false, false, false),
            ("AA==AAAA", false, false, false),
            ("AAAAAA", true, false, true),
            ("AAAAAA==", true, true, false),
            ("AAAAA~==", false, false, false),
            ("89+/", true, true, true),
            ("89-_", false, false, false),
            // The unused bits of the last char.
            ("AQ==", true, true, false),
            ("AB==", true, false, false),
            ("AP==", true, false, false),
            ("AAE=", true, true, false),
            ("AAB=", true, false, false),
            ("AQ", true, false, true),
            ("AB", true, false, false),
            ("AAE", true, false, true),
            ("AAB", true, false, false),
        ];
        let unpadded: Base64 = Base64::new(b'+', b'/', None).expect("the config is valid");
        for (data, valid, standard, unpadded_canonical) in test_cases {
            assert_eq!(Base64::STANDARD.is_valid(data), *valid, "data={data:?}");
            assert_eq!(
                Base64::STANDARD.is_canonical(data),
                *standard,
                "data={data:?}"
            );
            assert_eq!(
                unpadded.is_canonical(data),
                *unpadded_canonical,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical_with_a_custom_config() {
        let test_cases: &[(&str, bool, bool)] = &[
            // (data, is_valid, is_canonical)
            ("!@!@", true, true),
            ("AQ##", true, true),
            ("AQ", true, false),
            ("A@##", true, false),
            ("A!##", true, false),
            ("AQ==", false, false),
            ("+/+/", false, false),
        ];
        let base_64: Base64 = Base64::new(b'!', b'@', Some(b'#')).expect("the config is valid");
        for (data, valid, canonical) in test_cases {
            assert_eq!(base_64.is_valid(data), *valid, "data={data:?}");
            assert_eq!(base_64.is_canonical(data), *canonical, "data={data:?}");
        }
    }

    #[test]
    fn checks_every_byte() {
        // Every byte value at a few positions of a few blocks of data.
        for b in 0u8..=255 {
            let valid: bool = b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
            for len in (4..=100).step_by(4) {
                for i in [0, len / 2, len - 3] {
                    let data: Vec<u8> = (0..len)
                        .map(|j: usize| if i == j { b } else { b'A' })
                        .collect();
                    assert_eq!(
                        Base64::URL_SAFE.is_valid(&data),
                        valid,
                        "b={b:#04X} len={len} i={i}"
                    );
                }
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        assert_eq!(Base64::STANDARD.encode_as_string(b"Hello"), "SGVsbG8=");
        assert_eq!(Base64::URL_SAFE.encode_as_string([0xFB, 0xFF]), "-_8");
        assert_eq!(
            Base64::STANDARD
                .decode_as_vec("SGVsbG8=")
                .expect("the data is valid"),
            b"Hello"
        );
        assert_eq!(
            Base64::STANDARD
                .decode_as_vec("SGVsbG8")
                .expect("the data is valid"),
            b"Hello"
        );
        assert_eq!(
            Base64::URL_SAFE
                .decode_as_vec(String::from("-_8"))
                .expect("the data is valid"),
            b"\xFB\xFF"
        );
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (b"\x00\x10\x83", "ABCD"),
            (b"\xF3\xDF\xBF", "89+/"),
            (b"\xFF", "/w=="),
            (b"\xFF\xFF", "//8="),
            (b"\xFF\xFF\xFF", "////"),
        ];
        crate::test::test_string_encoder(&Base64::STANDARD, test_cases);

        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"\x00", "AA"),
            (b"\xFF", "_w"),
            (b"\x00\x00", "AAA"),
            (b"\xFF\xFF", "__8"),
            (b"\xF3\xDF\xBF", "89-_"),
            (b"\xFF\xFF\xFF\xFF", "_____w"),
        ];
        crate::test::test_string_encoder(&Base64::URL_SAFE, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("Zm9vYmFy", b"foobar"),
            ("AAAA", b"\x00\x00\x00"),
            ("89+/", b"\xF3\xDF\xBF"),
            ("AA==", b"\x00"),
            ("Ag==", b"\x02"),
            ("/w==", b"\xFF"),
            ("AAE=", b"\x00\x01"),
            ("//8=", b"\xFF\xFF"),
            ("//8", b"\xFF\xFF"),
            ("//////", b"\xFF\xFF\xFF\xFF"),
            ("//////=", b"\xFF\xFF\xFF\xFF"),
            ("//////==", b"\xFF\xFF\xFF\xFF"),
            ("///////=", b"\xFF\xFF\xFF\xFF\xFF"),
        ];
        crate::test::test_decoder(&Base64::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        let test_cases: &[(u8, u8, Option<u8>)] = &[
            (b'+', b'/', Some(b'=')),
            (b'+', b'/', None),
            (b'-', b'_', None),
            (b'-', b'_', Some(b'=')),
            (b'!', b'@', Some(b'#')),
        ];
        for (c63, c64, padding) in test_cases {
            let base_64: Base64 = Base64::new(*c63, *c64, *padding).expect("the config is valid");
            crate::test::test_round_trip(&base_64, &base_64, 200);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] =
            &[("", true), ("AA==", true), ("AA=", false), ("A", false)];
        crate::test::test_validator(&Base64::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (
                b"QQ=",
                None,
                "invalid number of chars with padding: 3 (must be a multiple of 4)",
            ),
            (b"QQ", None, "not canonical: the padding is missing"),
            (
                b"QR==",
                Some(1),
                "not canonical: the unused bits of the last char 'R' are set",
            ),
        ];
        crate::test::test_non_canonical_reasons(&Base64::STANDARD, test_cases);

        let test_cases: &[(&[u8], bool)] = &[
            (b"", true),
            (b"QQ==", true),
            (b"QUJD", true),
            (b"QR==", false),
        ];
        crate::test::test_canonical(&Base64::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"AA.A", Some(2), "invalid char '.'"),
            (b"A===", Some(1), "the padding is too long"),
            (b"AA=A", Some(2), "the padding is not at the end"),
            (b"AAAA\n", Some(4), "invalid byte 0x0A"),
            (
                b"AA=",
                None,
                "invalid number of chars with padding: 3 (must be a multiple of 4)",
            ),
            (
                b"AAAAA",
                None,
                "invalid number of chars: 5 (can't be 1 more than a multiple of 4)",
            ),
            (b"AAAAA===", Some(5), "the padding is too long"),
        ];
        crate::test::test_invalid_reasons(&Base64::STANDARD, test_cases);

        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"AA==", Some(2), "invalid char '='"),
            (b"AA+A", Some(2), "invalid char '+'"),
            (
                b"AAAAA",
                None,
                "invalid number of chars: 5 (can't be 1 more than a multiple of 4)",
            ),
        ];
        crate::test::test_invalid_reasons(&Base64::URL_SAFE, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn codes_data_in_parts() {
        for base_64 in [
            Base64::STANDARD,
            Base64::URL_SAFE,
            Base64::new(b'+', b'/', None).expect("the config is valid"),
        ] {
            crate::test::test_incremental(&base_64, 20);
        }
        let test_cases: &[&str] = &["", "Q", "QQ", "QQ==", "QQ==QQ==", "SGVsbG8", "SGVsbG8="];
        crate::test::test_incremental_decoder(&Base64::STANDARD, test_cases);
    }
}
