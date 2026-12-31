use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::IncrementalEncoder;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_32::Alphabet;
use crate::base_32::alphabet::{CROCKFORD_HYPHEN, LOWER_FLAG, UPPER_FLAG, VALID_FLAG};
use crate::base_32::decode::{
    CROCKFORD_LOOKUP, HEX_SHIFTS, STANDARD_SHIFTS, Z_BASE_32_LOOKUP, count_hyphens,
    crockford_decodable_len, decode, decode_without_hyphens, decoded_len, lookup_index,
};
use crate::base_32::encode::{encode, unpadded_len};
use crate::base_32::validate::{is_canonical_chars, is_chars};
use crate::util::{
    CharName, as_uninit, invalid_at, invalid_char, invalid_len, invalid_with, misplaced_padding,
    other_case, set_unused_bits,
};
use crate::{Case, Decoder, Encoder, Error, IncrementalDecoder, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Arguments, Debug, Formatter};
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding and validating base-32 data.
///
/// # Config
/// - The alphabet, the case and the padding char are configurable.
///
/// # Case
/// - The case only applies to encoding and [Self::is_canonical].
/// - Decoding and [Self::is_valid] accept either case.
///
/// # Padding
/// - Encoding pads the data if the config has a padding char.
/// - Decoding and [Self::is_valid] then accept data with or without the padding.
/// - [Self::is_canonical] requires the padding.
/// - Any padding is invalid if the config has no padding char.
///
/// # Crockford
/// - With Crockford's alphabet, decoding and [Self::is_valid] skip hyphens.
/// - They also read `I` and `L` as `1` and `O` as `0`.
/// - [Self::is_canonical] accepts none of these.
/// - The hyphens don't count toward the length of the data.
///
/// # Validation
/// - Decoding does not validate the data.
/// - Invalid data decodes to unspecified bytes without a panic.
/// - Check untrusted data with [Self::is_valid] or [Self::validate] first. Or decode it with
///   [Self::validated].
///
/// # Examples
/// ```
/// use enc::Case;
/// use enc::base_32::{Alphabet, Base32};
///
/// assert_eq!(Base32::STANDARD.encode_as_string(b"Hi"), "JBUQ====");
/// assert_eq!(Base32::HEX.encode_as_string(b"Hi"), "91KG====");
/// assert_eq!(Base32::Z_BASE_32.encode_as_string(b"Hi"), "jbwo");
///
/// let lower: Base32 =
///     Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid");
/// assert_eq!(lower.encode_as_string(b"Hi"), "jbuq");
/// assert_eq!(lower.decode_as_vec("JBUQ")?, b"Hi");
/// # Ok::<(), enc::Error>(())
/// ```
#[must_use]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Base32 {
    alphabet: Alphabet,
    case: Case,
    padding: Option<u8>,
}

impl Base32 {
    //! Constants

    /// The standard config from RFC 4648. (the default)
    pub const STANDARD: Self = Self {
        alphabet: Alphabet::Standard,
        case: Case::Upper,
        padding: Some(b'='),
    };

    /// The extended hex config from RFC 4648.
    pub const HEX: Self = Self {
        alphabet: Alphabet::Hex,
        case: Case::Upper,
        padding: Some(b'='),
    };

    /// Crockford's config, in uppercase without padding.
    pub const CROCKFORD: Self = Self {
        alphabet: Alphabet::Crockford,
        case: Case::Upper,
        padding: None,
    };

    /// The z-base-32 config, in lowercase without padding.
    pub const Z_BASE_32: Self = Self {
        alphabet: Alphabet::ZBase32,
        case: Case::Lower,
        padding: None,
    };
}

impl Base32 {
    //! Construction

    /// Creates the [Base32].
    ///
    /// # Note
    /// - It's `None` if the `padding` is not ASCII punctuation.
    /// - It's also `None` for a hyphen with Crockford's alphabet. That alphabet skips hyphens.
    #[must_use]
    pub const fn new(alphabet: Alphabet, case: Case, padding: Option<u8>) -> Option<Self> {
        match padding {
            Some(padding) if !padding.is_ascii_punctuation() => None,
            Some(CROCKFORD_HYPHEN) if matches!(alphabet, Alphabet::Crockford) => None,
            _ => Some(Self {
                alphabet,
                case,
                padding,
            }),
        }
    }

    /// Creates a copy of this config with another case.
    pub const fn with_case(mut self, case: Case) -> Self {
        self.case = case;
        self
    }

    /// Creates a copy of this config without padding.
    pub const fn without_padding(mut self) -> Self {
        self.padding = None;
        self
    }

    /// Creates a copy of this config with a padding char.
    ///
    /// # Note
    /// - It's `None` if the `padding` is not ASCII punctuation.
    /// - It's also `None` for a hyphen with Crockford's alphabet. That alphabet skips hyphens.
    #[must_use]
    pub const fn with_padding(self, padding: u8) -> Option<Self> {
        Self::new(self.alphabet, self.case, Some(padding))
    }
}

impl Default for Base32 {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Base32 {
    //! Properties

    /// Gets the alphabet.
    pub const fn alphabet(&self) -> Alphabet {
        self.alphabet
    }

    /// Gets the case.
    pub const fn case(&self) -> Case {
        self.case
    }

    /// Gets the padding char.
    #[must_use]
    pub const fn padding(&self) -> Option<u8> {
        self.padding
    }
}

impl Base32 {
    //! Chars

    /// Gets the 32 chars, indexed by value.
    #[inline(always)]
    pub(super) const fn chars(&self) -> &'static [u8; 32] {
        self.alphabet.chars(self.case)
    }

    /// Gets the shifts from the chars in either case to their 5-bit values, by high nibble.
    ///
    /// # Note
    /// - Only the standard and the extended hex alphabets have shifts. Their chars are 2 runs.
    /// - The others are decoded with their [Self::lookup].
    #[inline(always)]
    pub(super) const fn shifts(&self) -> [u8; 16] {
        match self.alphabet {
            Alphabet::Standard => STANDARD_SHIFTS,
            Alphabet::Hex => HEX_SHIFTS,
            Alphabet::Crockford | Alphabet::ZBase32 => [0; 16],
        }
    }

    /// Gets the values of the chars in either case and of the Crockford aliases, by [lookup_index].
    ///
    /// # Note
    /// - Only Crockford's alphabet and z-base-32 have lookups. Their chars are not 2 runs.
    /// - The others are decoded with their [Self::shifts].
    #[inline(always)]
    pub(super) const fn lookup(&self) -> &'static [u8; 64] {
        match self.alphabet {
            Alphabet::Crockford => &CROCKFORD_LOOKUP,
            Alphabet::ZBase32 => &Z_BASE_32_LOOKUP,
            Alphabet::Standard | Alphabet::Hex => &[0; 64],
        }
    }

    /// Decodes a char in either case as a 5-bit value.
    ///
    /// # Note
    /// - An invalid char decodes to an unspecified value without a panic.
    /// - The SIMD decoders compute the same value. So invalid data decodes the same on every
    ///   target.
    #[inline(always)]
    pub(super) const fn decode_char(&self, c: u8) -> u8 {
        if self.alphabet.is_lookup() {
            self.lookup()[lookup_index(c) as usize]
        } else {
            c.wrapping_add(self.shifts()[(c >> 4) as usize]) & 0x1F
        }
    }

    /// Checks if a byte can be in valid unpadded data.
    ///
    /// # Note
    /// - It is one of the 32 chars in either case, or a Crockford alias or hyphen.
    #[inline(always)]
    pub(super) const fn is_char(&self, c: u8) -> bool {
        if self.alphabet.is_lookup() {
            return self.alphabet.char_flags()[c as usize] & VALID_FLAG != 0;
        }
        let letter: u8 = (c | 0x20).wrapping_sub(b'a');
        // Only the standard and the extended hex alphabets are left.
        // The 2 cases compile to a select instead of a branch.
        if matches!(self.alphabet, Alphabet::Hex) {
            (c.wrapping_sub(b'0') < 10) | (letter < 22)
        } else {
            (letter < 26) | (c.wrapping_sub(b'2') < 6)
        }
    }

    /// Checks if a byte is one of the 32 chars in the case of this config.
    #[inline(always)]
    pub(super) const fn is_canonical_char(&self, c: u8) -> bool {
        if self.alphabet.is_lookup() {
            let flag: u8 = match self.case {
                Case::Upper => UPPER_FLAG,
                Case::Lower => LOWER_FLAG,
            };
            return self.alphabet.char_flags()[c as usize] & flag != 0;
        }
        let letter: u8 = match self.case {
            Case::Upper => c.wrapping_sub(b'A'),
            Case::Lower => c.wrapping_sub(b'a'),
        };
        // Only the standard and the extended hex alphabets are left.
        // The 2 cases compile to a select instead of a branch.
        if matches!(self.alphabet, Alphabet::Hex) {
            (c.wrapping_sub(b'0') < 10) | (letter < 22)
        } else {
            (letter < 26) | (c.wrapping_sub(b'2') < 6)
        }
    }
}

impl Base32 {
    //! Data

    /// Counts the hyphens that decoding skips.
    ///
    /// # Note
    /// - Only Crockford's alphabet skips hyphens. So it's `0` for the others.
    #[inline(always)]
    fn hyphens(&self, data: &[u8]) -> usize {
        match self.alphabet {
            Alphabet::Crockford => count_hyphens(data),
            Alphabet::Standard | Alphabet::Hex | Alphabet::ZBase32 => 0,
        }
    }

    /// Removes up to 6 padding chars from the end of the data and counts them.
    ///
    /// # Note
    /// - The Crockford hyphens between and after them are removed too. Those aren't counted.
    #[inline(always)]
    fn unpadded<'a>(&self, data: &'a [u8]) -> (&'a [u8], usize) {
        let Some(padding): Option<u8> = self.padding else {
            return (data, 0);
        };
        if self.alphabet != Alphabet::Crockford {
            let pads: usize = data
                .iter()
                .rev()
                .take(6)
                .take_while(|c: &&u8| **c == padding)
                .count();
            return (&data[..data.len() - pads], pads);
        }
        let mut pads: usize = 0;
        let mut split: usize = data.len();
        for (i, &c) in data.iter().enumerate().rev() {
            if c == padding {
                pads += 1;
                split = i;
                if pads == 6 {
                    break;
                }
            } else if c != CROCKFORD_HYPHEN {
                break;
            }
        }
        (&data[..split], pads)
    }
}

impl Base32 {
    //! Encoding

    /// Gets the length of `len` bytes encoded.
    ///
    /// # Note
    /// - It's `usize::MAX` if the length overflows. No target can hold that.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        if self.padding.is_some() {
            len.div_ceil(5).saturating_mul(8)
        } else {
            unpadded_len(len)
        }
    }

    /// Gets the length of the encoded data.
    #[must_use]
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        self.encoded_len_for(data.as_ref().len())
    }

    /// Encodes the data into a slice and gets the encoded length.
    ///
    /// # Errors
    /// - [Error::InsufficientTargetSpace] if the `target` is shorter than the encoded length.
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

    /// Appends the encoded data to a vec and gets the encoded length.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let data: &[u8] = data.as_ref();
        let encoded_len: usize = self.encoded_len(data);
        target.reserve(encoded_len);
        encode(self, data, &mut target.spare_capacity_mut()[..encoded_len]);
        // SAFETY: The encoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
        encoded_len
    }

    /// Encodes the data as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let mut vec: Vec<u8> = Vec::with_capacity(self.encoded_len(data));
        self.encode_to_vec(data, &mut vec);
        vec
    }

    /// Appends the encoded data to a string and gets the encoded length.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The chars and the padding of a config are ASCII.
        // So the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the data as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The chars and the padding of a config are ASCII. So the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Base32 {
    //! Decoding

    /// Gets the length of the decoded data.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded length is 1, 3 or 6 more than a multiple of 8.
    ///
    /// # Note
    /// - The length of Crockford data does not count its hyphens. So this reads the whole `data`.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        let (data, _): (&[u8], usize) = self.unpadded(data.as_ref());
        self.chars_decoded_len(data.len() - self.hyphens(data))
    }

    /// Decodes the data into a slice and gets the decoded length.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded length is 1, 3 or 6 more than a multiple of 8.
    /// - [Error::InsufficientTargetSpace] if the `target` is shorter than the decoded length.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let (data, _): (&[u8], usize) = self.unpadded(data.as_ref());
        let hyphens: usize = self.hyphens(data);
        let decoded_len: usize = self.chars_decoded_len(data.len() - hyphens)?;
        let Some(target): Option<&mut [u8]> = target.get_mut(..decoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        self.decode_unpadded(data, hyphens, unsafe { as_uninit(target) });
        Ok(decoded_len)
    }

    /// Appends the decoded data to a vec and gets the decoded length.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded length is 1, 3 or 6 more than a multiple of 8.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let (data, _): (&[u8], usize) = self.unpadded(data.as_ref());
        let hyphens: usize = self.hyphens(data);
        let decoded_len: usize = self.chars_decoded_len(data.len() - hyphens)?;
        target.reserve(decoded_len);
        self.decode_to_spare(data, hyphens, decoded_len, target);
        Ok(decoded_len)
    }

    /// Decodes the data as a vec.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the unpadded length is 1, 3 or 6 more than a multiple of 8.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let (data, _): (&[u8], usize) = self.unpadded(data.as_ref());
        let hyphens: usize = self.hyphens(data);
        let decoded_len: usize = self.chars_decoded_len(data.len() - hyphens)?;
        let mut vec: Vec<u8> = Vec::with_capacity(decoded_len);
        self.decode_to_spare(data, hyphens, decoded_len, &mut vec);
        Ok(vec)
    }

    /// Gets the length of `len` unpadded chars decoded.
    #[inline(always)]
    fn chars_decoded_len(&self, len: usize) -> Result<usize, Error> {
        match len % 8 {
            1 | 3 | 6 => Err(self.invalid_len_error(len)),
            _ => Ok(decoded_len(len)),
        }
    }

    /// Creates the error for unpadded data with an invalid length.
    ///
    /// # Note
    /// - The `len` does not count the Crockford hyphens.
    #[cold]
    #[inline(never)]
    fn invalid_len_error(&self, len: usize) -> Error {
        let rule: Arguments = format_args!("can't be 1, 3 or 6 more than a multiple of 8");
        invalid_len(self.counted_chars(false), len, rule)
    }

    /// Gets the name of the chars that a length counts.
    ///
    /// # Note
    /// - With `padding`, the length counts the padding chars too.
    /// - The counted chars are without the Crockford hyphens.
    fn counted_chars(&self, padding: bool) -> &'static str {
        match (padding, self.alphabet == Alphabet::Crockford) {
            (false, false) => "chars",
            (false, true) => "chars without hyphens",
            (true, false) => "chars with padding",
            (true, true) => "chars with padding and without hyphens",
        }
    }

    /// Decodes unpadded data.
    ///
    /// # Note
    /// - The `hyphens` must be what [Self::hyphens] counts in the `data`.
    /// - The `target` must be exactly as long as the decoded data.
    #[inline(always)]
    fn decode_unpadded(&self, data: &[u8], hyphens: usize, target: &mut [MaybeUninit<u8>]) {
        if hyphens == 0 {
            decode(self, data, target);
        } else {
            decode_without_hyphens(self, data, target);
        }
    }

    /// Decodes unpadded data into the spare capacity of a vec.
    ///
    /// # Note
    /// - The `hyphens` must be what [Self::hyphens] counts in the `data`.
    /// - The `target` must have room for the `decoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(
        &self,
        data: &[u8],
        hyphens: usize,
        decoded_len: usize,
        target: &mut Vec<u8>,
    ) {
        self.decode_unpadded(
            data,
            hyphens,
            &mut target.spare_capacity_mut()[..decoded_len],
        );
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
    }
}

impl Base32 {
    //! Validation

    /// Checks if the data is valid.
    ///
    /// # Note
    /// - Valid data is chars of this config in either case, with or without the padding.
    /// - Valid Crockford data can also have hyphens and the aliases `I`, `L` and `O`.
    /// - Padded data must have a length that is a multiple of 8.
    /// - The length does not count the Crockford hyphens.
    /// - The unused bits of the last char can be set. [Self::is_canonical] rejects them.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        let (unpadded, pads): (&[u8], usize) = self.unpadded(data);
        self.is_valid_len(unpadded.len() - self.hyphens(unpadded), pads) && is_chars(self, unpadded)
    }

    /// Checks that the data is valid.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the data is invalid by [Self::is_valid].
    ///
    /// # Note
    /// - With `alloc` enabled, the error names the first invalid char or the length.
    pub fn validate(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(self.invalid_error(data))
        }
    }

    /// Checks if the data is canonical.
    ///
    /// # Note
    /// - Canonical data is valid and in the case and padding of this config.
    /// - It has no unused bits set. With Crockford's alphabet, it also has no hyphens or aliases.
    /// - It is exactly what the encoding produces. So it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        let (unpadded, pads): (&[u8], usize) = self.unpadded(data);
        // A Crockford hyphen is not a canonical char. So neither part can hold one.
        data.len() == unpadded.len() + pads
            && (self.padding.is_none() || data.len().is_multiple_of(8))
            && self.is_valid_len(unpadded.len(), pads)
            && self.is_unused_bits_unset(unpadded)
            && is_canonical_chars(self, unpadded)
    }

    /// Checks that the data is canonical.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the data isn't canonical by [Self::is_canonical].
    ///
    /// # Note
    /// - With `alloc` enabled, the error says why. It has the reason of [Self::validate] or names
    ///   the first char that isn't canonical, the missing padding or the unused bits of the last
    ///   char.
    pub fn validate_canonical(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_canonical(data) {
            Ok(())
        } else {
            Err(self.non_canonical_error(data))
        }
    }

    /// Creates a decoder that checks the data with [Self::validate] first.
    pub const fn validated(self) -> Validated<Self> {
        Validated::new(self)
    }

    /// Creates the error for data that isn't canonical.
    ///
    /// # Note
    /// - It has the reason the data is invalid. Or else it names the first char that isn't
    ///   canonical. Or else it names the missing padding or the unused bits of the last char.
    #[cold]
    #[inline(never)]
    fn non_canonical_error(&self, data: &[u8]) -> Error {
        if !self.is_valid(data) {
            return self.invalid_error(data);
        }
        let (unpadded, _): (&[u8], usize) = self.unpadded(data);
        if let Some(index) = unpadded
            .iter()
            .position(|c: &u8| !self.is_canonical_char(*c))
        {
            self.non_canonical_char_error(data, index)
        } else if self.alphabet == Alphabet::Crockford
            && let Some(offset) = data[unpadded.len()..]
                .iter()
                .position(|c: &u8| *c == CROCKFORD_HYPHEN)
        {
            self.non_canonical_char_error(data, unpadded.len() + offset)
        } else {
            self.padding_or_unused_bits_error(data, unpadded)
        }
    }

    /// Creates the error for a valid char that isn't canonical.
    ///
    /// # Note
    /// - The char is a Crockford hyphen or alias, or a letter in the other case.
    fn non_canonical_char_error(&self, data: &[u8], index: usize) -> Error {
        let c: u8 = data[index];
        if c == CROCKFORD_HYPHEN {
            invalid_at(Some(index), "not canonical: hyphen")
        } else if c.is_ascii_alphabetic() && self.is_canonical_char(c ^ 0x20) {
            other_case(data, index)
        } else {
            let alias_of: u8 = self.chars()[self.decode_char(c) as usize];
            invalid_with(
                Some(index),
                "not canonical: alias",
                format_args!(
                    "not canonical: {} is an alias of {}",
                    CharName { c },
                    CharName { c: alias_of }
                ),
            )
        }
    }

    /// Creates the error for valid data that isn't canonical.
    ///
    /// # Note
    /// - It names the missing padding or else the unused bits of the last char.
    /// - The chars of the `data` must be canonical.
    /// - The `unpadded` data must be the `data` without its padding.
    fn padding_or_unused_bits_error(&self, data: &[u8], unpadded: &[u8]) -> Error {
        if self.padding.is_some() && !data.len().is_multiple_of(8) {
            invalid_at(None, "not canonical: the padding is missing")
        } else {
            debug_assert!(!self.is_unused_bits_unset(unpadded));
            match unpadded.len().checked_sub(1) {
                Some(index) => set_unused_bits(data, index),
                None => Error::invalid_encoded_data(),
            }
        }
    }

    /// Creates the error for invalid data.
    ///
    /// # Note
    /// - It names the first invalid char or misplaced padding. Or else it names the length with or
    ///   without the padding.
    /// - The lengths do not count the Crockford hyphens.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        let (unpadded, pads): (&[u8], usize) = self.unpadded(data);
        let chars: usize = unpadded.len() - self.hyphens(unpadded);
        if let Some(index) = unpadded.iter().position(|c: &u8| !self.is_char(*c)) {
            self.invalid_char_error(data, index)
        } else if pads != 0 && !(chars + pads).is_multiple_of(8) {
            let rule: Arguments = format_args!("must be a multiple of 8");
            invalid_len(self.counted_chars(true), chars + pads, rule)
        } else {
            self.invalid_len_error(chars)
        }
    }

    /// Creates the error for an invalid char.
    ///
    /// # Note
    /// - It names a misplaced padding char or else the invalid char.
    fn invalid_char_error(&self, data: &[u8], index: usize) -> Error {
        match self.padding {
            Some(padding) if data[index] == padding => {
                self.misplaced_padding_error(data, index, padding)
            }
            _ => invalid_char(data, index),
        }
    }

    /// Creates the error for a misplaced padding char.
    ///
    /// # Note
    /// - It names padding that is too long or not at the end.
    /// - The Crockford hyphens after the `padding` char are skipped.
    fn misplaced_padding_error(&self, data: &[u8], index: usize, padding: u8) -> Error {
        if self.alphabet != Alphabet::Crockford {
            return misplaced_padding(data, index);
        }
        let is_too_long: bool = data[index..]
            .iter()
            .all(|c: &u8| *c == padding || *c == CROCKFORD_HYPHEN);
        if is_too_long {
            invalid_at(Some(index), "the padding is too long")
        } else {
            invalid_at(Some(index), "the padding is not at the end")
        }
    }

    /// Checks if the numbers of chars and padding chars form a valid length.
    ///
    /// # Note
    /// - The `chars` do not count the Crockford hyphens.
    #[inline(always)]
    fn is_valid_len(&self, chars: usize, pads: usize) -> bool {
        (pads == 0 || (chars + pads).is_multiple_of(8)) && !matches!(chars % 8, 1 | 3 | 6)
    }

    /// Checks if the unused bits of the last char are unset.
    ///
    /// # Note
    /// - The `data` must be unpadded.
    /// - The result is unspecified if the `data` has invalid chars or hyphens.
    #[inline(always)]
    fn is_unused_bits_unset(&self, data: &[u8]) -> bool {
        // 2, 4, 5 and 7 chars hold 1, 2, 3 and 4 bytes. They have 2, 4, 1 and 3 bits left over.
        let unused: u8 = match data.len() % 8 {
            2 => 0x03,
            4 => 0x0F,
            5 => 0x01,
            7 => 0x07,
            _ => 0x00,
        };
        data.last()
            .is_none_or(|c: &u8| self.decode_char(*c) & unused == 0)
    }
}

impl Encoder for Base32 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base32::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base32::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base32::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base32::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base32 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base32::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base32::encode_as_string(self, data)
    }
}

impl Decoder for Base32 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Base32::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base32::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base32::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base32::decode_as_vec(self, data)
    }
}

impl Validator for Base32 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base32::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base32::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base32::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base32::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl IncrementalEncoder for Base32 {
    fn block_len(&self) -> usize {
        5
    }
}

impl IncrementalDecoder for Base32 {
    fn decodable_len(&self, data: &[u8]) -> usize {
        match self.alphabet {
            Alphabet::Crockford => crockford_decodable_len(data),
            _ => data.len() / 8 * 8,
        }
    }
}

impl Debug for Base32 {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Base32")
            .field("alphabet", &self.alphabet)
            .field("case", &self.case)
            .field("padding", &self.padding.map(|p: u8| p as char))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alphabets to test.
    const ALPHABETS: [Alphabet; 4] = [
        Alphabet::Standard,
        Alphabet::Hex,
        Alphabet::Crockford,
        Alphabet::ZBase32,
    ];

    /// The configs to test, with every alphabet in both cases. Some have padding.
    const CONFIGS: [Base32; 8] = [
        Base32::STANDARD,
        Base32::HEX,
        Base32::CROCKFORD,
        Base32::Z_BASE_32,
        Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid"),
        Base32::new(Alphabet::Hex, Case::Lower, Some(b'#')).expect("the config is valid"),
        Base32::new(Alphabet::Crockford, Case::Lower, Some(b'=')).expect("the config is valid"),
        Base32::new(Alphabet::ZBase32, Case::Upper, Some(b'=')).expect("the config is valid"),
    ];

    /// Crockford's config, in uppercase with padding.
    const CROCKFORD_PADDED: Base32 =
        Base32::new(Alphabet::Crockford, Case::Upper, Some(b'=')).expect("the config is valid");

    #[test]
    fn accepts_only_ascii_punctuation_as_padding() {
        let test_cases: &[(Option<u8>, bool)] = &[
            (None, true),
            (Some(b'='), true),
            (Some(b'#'), true),
            // The padding must be ASCII punctuation.
            (Some(b'A'), false),
            (Some(b'2'), false),
            (Some(b' '), false),
            (Some(0x80), false),
        ];
        for (padding, expected) in test_cases {
            for alphabet in ALPHABETS {
                let result: Option<Base32> = Base32::new(alphabet, Case::Upper, *padding);
                assert_eq!(
                    result.is_some(),
                    *expected,
                    "alphabet={alphabet:?} padding={padding:?}"
                );
            }
        }
    }

    #[test]
    fn builds_each_constant() {
        let standard: Option<Base32> = Base32::new(Alphabet::Standard, Case::Upper, Some(b'='));
        assert_eq!(standard, Some(Base32::STANDARD));
        let hex: Option<Base32> = Base32::new(Alphabet::Hex, Case::Upper, Some(b'='));
        assert_eq!(hex, Some(Base32::HEX));
        let crockford: Option<Base32> = Base32::new(Alphabet::Crockford, Case::Upper, None);
        assert_eq!(crockford, Some(Base32::CROCKFORD));
        let z_base_32: Option<Base32> = Base32::new(Alphabet::ZBase32, Case::Lower, None);
        assert_eq!(z_base_32, Some(Base32::Z_BASE_32));
        assert_eq!(Base32::default(), Base32::STANDARD);
    }

    #[test]
    fn rejects_hyphen_padding_only_for_crockford() {
        let hyphen: Option<Base32> = Base32::new(Alphabet::Crockford, Case::Upper, Some(b'-'));
        assert_eq!(hyphen, None);
        let hyphen: Option<Base32> = Base32::new(Alphabet::ZBase32, Case::Lower, Some(b'-'));
        assert!(hyphen.is_some());
    }

    #[test]
    fn copies_the_config_with_another_case_and_padding() {
        assert_eq!(
            Base32::STANDARD.with_case(Case::Lower).without_padding(),
            Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid")
        );
        assert_eq!(
            Base32::CROCKFORD.with_padding(b'='),
            Base32::new(Alphabet::Crockford, Case::Upper, Some(b'='))
        );
        assert_eq!(Base32::CROCKFORD.with_padding(b'-'), None);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_ascii_with_every_config() {
        // Every config that [Base32::new] accepts must encode as ASCII.
        // The `unsafe` of [Base32::encode_as_string] relies on it.
        let data: Vec<u8> = (0u8..=255).collect();
        for alphabet in ALPHABETS {
            for case in [Case::Upper, Case::Lower] {
                for padding in (0u8..=255).map(Some).chain([None]) {
                    if let Some(base_32) = Base32::new(alphabet, case, padding) {
                        let encoded: String = base_32.encode_as_string(&data);
                        assert!(encoded.is_ascii(), "base_32={base_32:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = Base32::STANDARD.encoded_len_for(1);
        assert_eq!(LEN, 8);

        for len in (0..=20).chain([
            isize::MAX as usize,
            usize::MAX / 2 + 1,
            usize::MAX - 1,
            usize::MAX,
        ]) {
            for base_32 in CONFIGS {
                assert_eq!(
                    base_32.encoded_len_for(len),
                    expected_encoded_len(&base_32, len),
                    "base_32={base_32:?} len={len}"
                );
            }
        }
    }

    /// Gets the length of `len` bytes encoded.
    ///
    /// # Note
    /// - It's `usize::MAX` if the length overflows.
    fn expected_encoded_len(base_32: &Base32, len: usize) -> usize {
        let expected: u128 = match base_32.padding() {
            Some(_) => (len as u128).div_ceil(5) * 8,
            None => (len as u128 * 8).div_ceil(5),
        };
        expected.min(usize::MAX as u128) as usize
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
        for len in 0..=20 {
            let data: Vec<u8> = vec![0xA5; len];
            for base_32 in CONFIGS {
                let encoded_len: usize = base_32.encoded_len(&data);
                let mut target: Vec<u8> = vec![0; encoded_len];
                assert_eq!(
                    base_32
                        .encode_to_slice(&data, &mut target)
                        .expect("the target has room"),
                    encoded_len,
                    "base_32={base_32:?} len={len}"
                );
                assert_eq!(
                    base_32.decoded_len(&target).expect("the data is valid"),
                    len,
                    "base_32={base_32:?} len={len}"
                );
            }
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 10] = [0xA5; 10];
        assert_eq!(
            Base32::STANDARD
                .encode_to_slice(b"\xFF", &mut target)
                .expect("the target has room"),
            8
        );
        assert_eq!(&target, b"74======\xA5\xA5");

        let result: Result<usize, Error> =
            Base32::STANDARD.encode_to_slice(b"\xFF\xFF\xFF\xFF\xFF\xFF", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            Base32::STANDARD
                .decode_to_slice("777Q====", &mut target)
                .expect("the data is valid"),
            2
        );
        assert_eq!(&target, b"\xFF\xFF\xA5");
    }

    #[test]
    fn rejects_invalid_lens_and_short_targets() {
        let mut target: [u8; 3] = [0xA5; 3];
        let test_cases: &[&str] = &["A", "AAA", "AAAAAA", "AAAAAAAAA", "A======", "AAA====="];
        for data in test_cases {
            let result: Result<usize, Error> = Base32::STANDARD.decode_to_slice(data, &mut target);
            assert!(
                matches!(result, Err(Error::InvalidEncodedData(_))),
                "data={data}"
            );
        }

        let result: Result<usize, Error> = Base32::STANDARD.decode_to_slice("AAAAAAA", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decodes_crockford_data_with_hyphens_and_aliases() {
        // The hyphens are skipped. So they don't count toward the length.
        let test_cases: &[(&str, Option<&[u8]>)] = &[
            ("", Some(b"")),
            ("-", Some(b"")),
            ("ZZZ-G", Some(b"\xFF\xFF")),
            ("-Z-Z-Z-G-", Some(b"\xFF\xFF")),
            ("zz--zg", Some(b"\xFF\xFF")),
            ("Z-Z", Some(b"\xFF")),
            ("Z-", None),
            ("ZZZ-", None),
            ("ZZZZZ-Z", None),
            ("0OoIiLl1", Some(b"\x00\x00\x10\x84\x21")),
        ];
        for (data, expected) in test_cases {
            let mut target: [u8; 8] = [0xA5; 8];
            let result: Result<usize, Error> = Base32::CROCKFORD.decode_to_slice(data, &mut target);
            match expected {
                Some(expected) => {
                    let decoded_len: usize = result.expect("the data is valid");
                    assert_eq!(decoded_len, expected.len(), "data={data:?}");
                    assert_eq!(&target[..expected.len()], *expected, "data={data:?}");
                }
                None => {
                    assert!(
                        matches!(result, Err(Error::InvalidEncodedData(_))),
                        "data={data:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn skips_hyphens_only_for_crockford() {
        // Only Crockford's alphabet skips the hyphens.
        let result: Result<usize, Error> = Base32::Z_BASE_32.decode_to_slice("9-9", &mut [0; 8]);
        assert!(matches!(result, Err(Error::InvalidEncodedData(_))));
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool, bool)] = &[
            // (data, is_valid, standard is_canonical, lowercase unpadded is_canonical)
            ("", true, true, true),
            ("A", false, false, false),
            ("AA", true, false, false),
            ("aa", true, false, true),
            ("AAA", false, false, false),
            ("AAAA", true, false, false),
            ("AAAAA", true, false, false),
            ("AAAAAA", false, false, false),
            ("AAAAAAA", true, false, false),
            ("AAAAAAAA", true, true, false),
            ("aaaaaaaa", true, false, true),
            ("AA======", true, true, false),
            ("AAAA====", true, true, false),
            ("AAAAA===", true, true, false),
            ("AAAAAAA=", true, true, false),
            ("AAA=====", false, false, false),
            ("AAAAAA==", false, false, false),
            ("AA=====", false, false, false),
            ("A=======", false, false, false),
            ("========", false, false, false),
            ("AA======AAAAAAAA", false, false, false),
            ("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567", true, true, false),
            ("abcdefghijklmnopqrstuvwxyz234567", true, false, true),
            ("AbCdEfGh", true, false, false),
            ("AAAAAAA1", false, false, false),
            ("AAAAAAA8", false, false, false),
            ("AAAAAAA@", false, false, false),
            // The unused bits of the last char can be set.
            ("AE======", true, true, false),
            ("AB======", true, false, false),
            ("AAAQ====", true, true, false),
            ("AAAB====", true, false, false),
            ("AAAAC===", true, true, false),
            ("AAAAB===", true, false, false),
            ("AAAAAAI=", true, true, false),
            ("AAAAAAB=", true, false, false),
            ("ae", true, false, true),
            ("ab", true, false, false),
        ];
        let lower: Base32 =
            Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid");
        for (data, valid, standard, lower_canonical) in test_cases {
            assert_eq!(Base32::STANDARD.is_valid(data), *valid, "data={data:?}");
            assert_eq!(
                Base32::STANDARD.is_canonical(data),
                *standard,
                "data={data:?}"
            );
            assert_eq!(lower.is_canonical(data), *lower_canonical, "data={data:?}");
        }
    }

    #[test]
    fn checks_if_crockford_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool)] = &[
            // (data, is_valid, is_canonical)
            ("", true, true),
            ("0123456789ABCDEFGHJKMNPQRSTVWXYZ", true, true),
            ("0123456789abcdefghjkmnpqrstvwxyz", true, false),
            ("ZZZG", true, true),
            ("ZZZH", true, false),
            ("ZZZ", false, false),
            // The hyphens are skipped.
            ("-", true, false),
            ("ZZZ-G", true, false),
            ("-Z-Z-Z-G-", true, false),
            ("ZZZ-", false, false),
            ("Z-", false, false),
            // The aliases are read as other chars.
            ("IL", true, false),
            ("O0", true, false),
            ("il", true, false),
            ("U0", false, false),
            ("u0", false, false),
            ("_0", false, false),
        ];
        for (data, valid, canonical) in test_cases {
            assert_eq!(Base32::CROCKFORD.is_valid(data), *valid, "data={data:?}");
            assert_eq!(
                Base32::CROCKFORD.is_canonical(data),
                *canonical,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn checks_if_padded_crockford_data_is_valid_and_canonical() {
        let padded: Base32 = CROCKFORD_PADDED;
        let test_cases: &[(&str, bool, bool)] = &[
            ("ZZZG====", true, true),
            ("ZZZ-G====", true, false),
            ("ZZZ-G===", false, false),
            ("ZZZG", true, false),
            ("CR==-====", true, false),
            ("CR======-", true, false),
            ("AAAA==--------==", true, false),
            ("CR===---====", false, false),
            ("CR======A", false, false),
        ];
        for (data, valid, canonical) in test_cases {
            assert_eq!(padded.is_valid(data), *valid, "data={data:?}");
            assert_eq!(padded.is_canonical(data), *canonical, "data={data:?}");
        }
    }

    #[test]
    fn decodes_and_validates_hyphens_in_the_padding() {
        let padded: Base32 = CROCKFORD_PADDED;
        let mut out: [u8; 1] = [0; 1];
        assert_eq!(
            padded
                .decode_to_slice("CR==-====", &mut out)
                .expect("the data is valid"),
            1
        );
        assert_eq!(&out, b"f");
        assert_eq!(
            padded
                .decode_to_slice("CR======-", &mut out)
                .expect("the data is valid"),
            1
        );
        assert_eq!(&out, b"f");
        assert_eq!(
            padded
                .validate_canonical("CR==-====")
                .expect_err("the data is not canonical")
                .index(),
            Some(4)
        );
        assert_eq!(
            padded
                .validate_canonical("CR======-")
                .expect_err("the data is not canonical")
                .index(),
            Some(8)
        );
        assert_eq!(
            padded
                .validate("CR===---====")
                .expect_err("the data is invalid")
                .to_string(),
            "invalid encoded data at index 2: the padding is too long"
        );
    }

    #[test]
    fn checks_every_byte() {
        let test_cases: [(Base32, &[u8]); 4] = [
            (Base32::STANDARD, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"),
            (Base32::HEX, b"0123456789ABCDEFGHIJKLMNOPQRSTUV"),
            (Base32::CROCKFORD, b"0123456789ABCDEFGHIJKLMNOPQRSTVWXYZ-"),
            (Base32::Z_BASE_32, b"YBNDRFG8EJKMCPQXOT1UWISZA345H769"),
        ];
        for (base_32, chars) in test_cases {
            // Every byte value at a few positions of a few blocks of data.
            for b in 0u8..=255 {
                let valid: bool = chars.contains(&b.to_ascii_uppercase());
                for len in (8..=200).step_by(8) {
                    for i in [0, len / 2, len - 3] {
                        let data: Vec<u8> = with_byte(base_32.chars()[0], b, len, i);
                        assert_eq!(
                            base_32.is_valid(&data),
                            valid,
                            "base_32={base_32:?} b={b:#04X} len={len} i={i}"
                        );
                    }
                }
            }
        }
    }

    /// Creates a run of a zero char with another byte at an index.
    ///
    /// # Note
    /// - Crockford's alphabet skips hyphens. So a hyphen comes with one more `zero`. This keeps a
    ///   valid length.
    fn with_byte(zero: u8, b: u8, len: usize, i: usize) -> Vec<u8> {
        (0..len)
            .map(|j: usize| if i == j { b } else { zero })
            .chain((b == b'-').then_some(zero))
            .collect()
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        assert_eq!(Base32::STANDARD.encode_as_string(b"Hello"), "JBSWY3DP");
        assert_eq!(Base32::HEX.encode_as_string([0xFF]), "VS======");
        assert_eq!(
            Base32::STANDARD
                .decode_as_vec("JBSWY3DP")
                .expect("the data is valid"),
            b"Hello"
        );
        assert_eq!(
            Base32::STANDARD
                .decode_as_vec("jbswy3dp")
                .expect("the data is valid"),
            b"Hello"
        );
        assert_eq!(
            Base32::HEX
                .decode_as_vec(String::from("VS"))
                .expect("the data is valid"),
            b"\xFF"
        );
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "MY======"),
            (b"fo", "MZXQ===="),
            (b"foo", "MZXW6==="),
            (b"foob", "MZXW6YQ="),
            (b"fooba", "MZXW6YTB"),
            (b"foobar", "MZXW6YTBOI======"),
            (b"\x00\x44\x32\x14\xC7", "ABCDEFGH"),
            (b"\xFF\xFF\xFF\xFF\xFF", "77777777"),
        ];
        crate::test::test_string_encoder(&Base32::STANDARD, test_cases);

        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "CO======"),
            (b"fo", "CPNG===="),
            (b"foo", "CPNMU==="),
            (b"foob", "CPNMUOG="),
            (b"fooba", "CPNMUOJ1"),
            (b"foobar", "CPNMUOJ1E8======"),
        ];
        crate::test::test_string_encoder(&Base32::HEX, test_cases);

        let test_cases: &[(&[u8], &str)] = &[(b"", ""), (b"f", "co"), (b"foobar", "cpnmuoj1e8")];
        let lower: Base32 =
            Base32::new(Alphabet::Hex, Case::Lower, None).expect("the config is valid");
        crate::test::test_string_encoder(&lower, test_cases);

        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "CR"),
            (b"fo", "CSQG"),
            (b"foo", "CSQPY"),
            (b"foob", "CSQPYRG"),
            (b"fooba", "CSQPYRK1"),
            (b"foobar", "CSQPYRK1E8"),
            (b"Hello, World!", "91JPRV3F5GG5EVVJDHJ22"),
            (b"\x00\x44\x32\x14\xC7", "01234567"),
            (b"\xFF\xFF\xFF\xFF\xFF", "ZZZZZZZZ"),
        ];
        crate::test::test_string_encoder(&Base32::CROCKFORD, test_cases);

        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "ca"),
            (b"foobar", "c3zs6aubqe"),
            (b"\xF0\xBF\xC7", "6n9hq"),
            (b"\xD4\x7A\x04", "4t7ye"),
            (b"\x00\x44\x32\x14\xC7", "ybndrfg8"),
            (b"\xFF\xFF\xFF\xFF\xFF", "99999999"),
        ];
        crate::test::test_string_encoder(&Base32::Z_BASE_32, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("MZXW6YTBOI======", b"foobar"),
            ("MZXW6YTBOI", b"foobar"),
            ("mzxw6ytboi", b"foobar"),
            ("MZXW6YQ=", b"foob"),
            ("MZXW6", b"foo"),
            ("MZXQ", b"fo"),
            ("MY", b"f"),
            ("ABCDEFGH", b"\x00\x44\x32\x14\xC7"),
            ("77777777", b"\xFF\xFF\xFF\xFF\xFF"),
        ];
        crate::test::test_decoder(&Base32::STANDARD, test_cases);

        let test_cases: &[(&str, &[u8])] =
            &[("CPNMUOJ1E8======", b"foobar"), ("cpnmuoj1e8", b"foobar")];
        crate::test::test_decoder(&Base32::HEX, test_cases);

        let test_cases: &[(&str, &[u8])] = &[
            ("CSQPYRK1E8", b"foobar"),
            ("csqpyrk1e8", b"foobar"),
            ("CSQPY-RK1E8", b"foobar"),
            ("CSQ-PYR-K1E-8", b"foobar"),
            ("CSQPYRKIE8", b"foobar"),
            ("CSQPYRKLE8", b"foobar"),
            ("OI234567", b"\x00\x44\x32\x14\xC7"),
        ];
        crate::test::test_decoder(&Base32::CROCKFORD, test_cases);

        let test_cases: &[(&str, &[u8])] = &[
            ("c3zs6aubqe", b"foobar"),
            ("C3ZS6AUBQE", b"foobar"),
            ("6n9hq", b"\xF0\xBF\xC7"),
            ("4t7ye", b"\xD4\x7A\x04"),
        ];
        crate::test::test_decoder(&Base32::Z_BASE_32, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        for base_32 in CONFIGS {
            crate::test::test_round_trip(&base_32, &base_32, 200);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("AA======", true),
            ("AA=====", false),
            ("A", false),
        ];
        crate::test::test_validator(&Base32::STANDARD, test_cases);

        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("ZZZ-G", true),
            ("ZZZ-", false),
            ("ZZZU", false),
        ];
        crate::test::test_validator(&Base32::CROCKFORD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (
                b"MZXW6=",
                None,
                "invalid number of chars with padding: 6 (must be a multiple of 8)",
            ),
            (b"mZXW6===", Some(0), "not canonical: lowercase char 'm'"),
            (b"MZXW6", None, "not canonical: the padding is missing"),
            (
                b"MZXW7===",
                Some(4),
                "not canonical: the unused bits of the last char '7' are set",
            ),
        ];
        crate::test::test_non_canonical_reasons(&Base32::STANDARD, test_cases);

        let test_cases: &[(&[u8], bool)] = &[
            (b"", true),
            (b"MZXW6===", true),
            (b"MZXW6YTB", true),
            (b"MZXW6", false),
        ];
        crate::test::test_canonical(&Base32::STANDARD, test_cases);

        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"91JP-RV3F", Some(4), "not canonical: hyphen"),
            (
                b"91JPRV3I",
                Some(7),
                "not canonical: char 'I' is an alias of char '1'",
            ),
            (
                b"91JPRV3L",
                Some(7),
                "not canonical: char 'L' is an alias of char '1'",
            ),
            (
                b"91JPRV3O",
                Some(7),
                "not canonical: char 'O' is an alias of char '0'",
            ),
        ];
        crate::test::test_non_canonical_reasons(&Base32::CROCKFORD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"AA.A", Some(2), "invalid char '.'"),
            (b"A=======", Some(1), "the padding is too long"),
            (b"AA=A", Some(2), "the padding is not at the end"),
            (
                b"AA=====",
                None,
                "invalid number of chars with padding: 7 (must be a multiple of 8)",
            ),
            (
                b"A",
                None,
                "invalid number of chars: 1 (can't be 1, 3 or 6 more than a multiple of 8)",
            ),
            (
                b"AAA=====",
                None,
                "invalid number of chars: 3 (can't be 1, 3 or 6 more than a multiple of 8)",
            ),
        ];
        crate::test::test_invalid_reasons(&Base32::STANDARD, test_cases);

        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"ZZZU", Some(3), "invalid char 'U'"),
            (
                b"ZZZ-",
                None,
                concat!(
                    "invalid number of chars without hyphens: 3 ",
                    "(can't be 1, 3 or 6 more than a multiple of 8)"
                ),
            ),
            (
                b"Z-Z-Z",
                None,
                concat!(
                    "invalid number of chars without hyphens: 3 ",
                    "(can't be 1, 3 or 6 more than a multiple of 8)"
                ),
            ),
        ];
        crate::test::test_invalid_reasons(&Base32::CROCKFORD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn codes_data_in_parts() {
        for base_32 in [
            Base32::STANDARD,
            Base32::HEX,
            Base32::CROCKFORD,
            Base32::Z_BASE_32,
            Base32::new(Alphabet::Crockford, Case::Lower, Some(b'=')).expect("the config is valid"),
        ] {
            crate::test::test_incremental(&base_32, 30);
        }
        let test_cases: &[&str] = &[
            "MZXW6===",
            "MZXW6YQ",
            "MZXW6YTBOI======MZXW6===",
            "91JP-RV3F-41BP-YWKC-CGGG",
            "-9-1-J-P-R-V-3-F-4-1-B-P-Y-W-K-C-C-G-G-G-",
            "--------",
            "91JPRV3F-",
        ];
        crate::test::test_incremental_decoder(&Base32::CROCKFORD, test_cases);
        crate::test::test_incremental_decoder(&Base32::STANDARD, test_cases);
    }
}
