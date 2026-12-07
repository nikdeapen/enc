use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_32::{Alphabet, Case};
use crate::data::base_32::decode::{HEX_SHIFTS, STANDARD_SHIFTS, decode, decoded_len};
use crate::data::base_32::encode::{encode, unpadded_len};
use crate::data::base_32::validate::{is_canonical_chars, is_chars};
use crate::data::util::as_uninit;
use crate::{Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::format;
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};

/// Responsible for encoding, decoding & validating base-32 data.
///
/// # Config
/// The alphabet, the case & the padding char are configurable.
///
/// # Case
/// The case only applies to encoding & `is_canonical`. Decoding & `is_valid` accept either case.
///
/// # Padding
/// Encoding pads the data if the config has a padding char.
///
/// Decoding & `is_valid` accept data with or without the padding, & `is_canonical` requires it.
///
/// # Validation
/// Decoding does not validate the data, so invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` first, or decode it with `validated`.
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
}

impl Base32 {
    //! Construction

    /// Creates a base-32 config with the `alphabet`, the `case` & the optional `padding` char.
    ///
    /// Returns `None` if the `padding` is not ASCII punctuation.
    pub const fn new(alphabet: Alphabet, case: Case, padding: Option<u8>) -> Option<Self> {
        match padding {
            Some(padding) if !padding.is_ascii_punctuation() => None,
            _ => Some(Self {
                alphabet,
                case,
                padding,
            }),
        }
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
    pub const fn padding(&self) -> Option<u8> {
        self.padding
    }
}

impl Base32 {
    //! Chars

    /// Gets the 32 chars, indexed by value.
    #[inline(always)]
    pub(crate) const fn chars(&self) -> &'static [u8; 32] {
        self.alphabet.chars(self.case)
    }

    /// Gets the shifts from the chars in either case to their 5-bit values, by high nibble.
    #[inline(always)]
    pub(crate) const fn shifts(&self) -> [u8; 16] {
        match self.alphabet {
            Alphabet::Standard => STANDARD_SHIFTS,
            Alphabet::Hex => HEX_SHIFTS,
        }
    }

    /// Decodes the char `c` in either case as a 5-bit value.
    ///
    /// # Note
    /// - An invalid char decodes to an unspecified value without a panic.
    /// - The SIMD decoders compute the same value, so invalid data decodes the same on every target.
    #[inline(always)]
    pub(crate) const fn decode_char(&self, c: u8) -> u8 {
        c.wrapping_add(self.shifts()[(c >> 4) as usize]) & 0x1F
    }

    /// Checks if `c` is one of the 32 chars in either case.
    #[inline(always)]
    pub(crate) const fn is_char(&self, c: u8) -> bool {
        let letter: u8 = (c | 0x20).wrapping_sub(b'a');
        match self.alphabet {
            Alphabet::Standard => (letter < 26) | (c.wrapping_sub(b'2') < 6),
            Alphabet::Hex => (c.wrapping_sub(b'0') < 10) | (letter < 22),
        }
    }

    /// Checks if `c` is one of the 32 chars in the case of this config.
    #[inline(always)]
    pub(crate) const fn is_canonical_char(&self, c: u8) -> bool {
        let letter: u8 = match self.case {
            Case::Upper => c.wrapping_sub(b'A'),
            Case::Lower => c.wrapping_sub(b'a'),
        };
        match self.alphabet {
            Alphabet::Standard => (letter < 26) | (c.wrapping_sub(b'2') < 6),
            Alphabet::Hex => (c.wrapping_sub(b'0') < 10) | (letter < 22),
        }
    }

    /// Removes up to 6 padding chars from the end of the `data`.
    #[inline(always)]
    fn unpadded<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        let Some(padding) = self.padding else {
            return data;
        };
        let pads: usize = data
            .iter()
            .rev()
            .take(6)
            .take_while(|c| **c == padding)
            .count();
        &data[..data.len() - pads]
    }
}

impl Base32 {
    //! Encoding

    /// Gets the length of the encoded `data`.
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        let len: usize = data.as_ref().len();
        if self.padding.is_some() {
            // A slice holds at most `isize::MAX` bytes, so this cannot overflow.
            len.div_ceil(5) * 8
        } else {
            unpadded_len(len)
        }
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

    /// Encodes the `data` as a vec.
    #[cfg(feature = "alloc")]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let mut vec: Vec<u8> = Vec::with_capacity(self.encoded_len(data));
        self.encode_to_vec(data, &mut vec);
        vec
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The chars & the padding of a config are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    #[cfg(feature = "alloc")]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The chars & the padding of a config are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Base32 {
    //! Decoding

    /// Gets the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1, 3 or 6 more than a multiple of 8.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        self.unpadded_decoded_len(self.unpadded(data.as_ref()))
    }

    /// Gets the length of the decoded unpadded `data`.
    #[inline(always)]
    fn unpadded_decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        match data.len() % 8 {
            1 | 3 | 6 => Err(self.invalid_len_error(data.len())),
            _ => Ok(decoded_len(data.len())),
        }
    }

    /// Creates the error for unpadded data with the invalid `len`.
    ///
    /// # Note
    /// - This is out of line, since building the error inline slows down every call.
    #[cold]
    #[inline(never)]
    fn invalid_len_error(&self, len: usize) -> Error {
        #[cfg(feature = "alloc")]
        let error: Error =
            Error::invalid_encoded_data_with(format!("invalid number of chars: {len}"));
        #[cfg(not(feature = "alloc"))]
        let error: Error = {
            let _: usize = len;
            Error::invalid_encoded_data()
        };
        error
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1, 3 or 6 more than a multiple of 8.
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
    /// - `InvalidEncodedData` if the unpadded `data` length is 1, 3 or 6 more than a multiple of 8.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let data: &[u8] = self.unpadded(data.as_ref());
        let decoded_len: usize = self.unpadded_decoded_len(data)?;
        target.reserve(decoded_len);
        decode(self, data, &mut target.spare_capacity_mut()[..decoded_len]);
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        Ok(decoded_len)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the unpadded `data` length is 1, 3 or 6 more than a multiple of 8.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        let mut vec: Vec<u8> = Vec::with_capacity(self.decoded_len(data)?);
        self.decode_to_vec(data, &mut vec)?;
        Ok(vec)
    }
}

impl Base32 {
    //! Validation

    /// Checks if the `data` is valid: chars of this config in either case, with or without the padding.
    ///
    /// # Note
    /// - Padded data must have a length that is a multiple of 8.
    /// - The unused bits of the last char can be set. (see `is_canonical`)
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        let unpadded: &[u8] = self.unpadded(data);
        self.is_valid_len(data, unpadded) && is_chars(self, unpadded)
    }

    /// Checks if the `data` is canonical: valid, in the case & padded like this config, & with no unused bits set.
    ///
    /// Canonical data is exactly what the encoding produces, so it round-trips byte for byte.
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        let unpadded: &[u8] = self.unpadded(data);
        (self.padding.is_none() || data.len().is_multiple_of(8))
            && self.is_valid_len(data, unpadded)
            && is_canonical_chars(self, unpadded)
            && self.has_unset_unused_bits(unpadded)
    }

    /// Creates a decoder that checks the data with `is_valid` before decoding it.
    pub const fn validated(self) -> Validated<Self> {
        Validated::new(self)
    }

    /// Checks if the `data` with its `unpadded` part has a valid length.
    #[inline(always)]
    fn is_valid_len(&self, data: &[u8], unpadded: &[u8]) -> bool {
        (unpadded.len() == data.len() || data.len().is_multiple_of(8))
            && !matches!(unpadded.len() % 8, 1 | 3 | 6)
    }

    /// Checks if the unused bits of the last char of the valid, unpadded `data` are unset.
    #[inline(always)]
    fn has_unset_unused_bits(&self, data: &[u8]) -> bool {
        // 2, 4, 5 & 7 chars hold 1, 2, 3 & 4 bytes, with 2, 4, 1 & 3 bits left over.
        let unused: u8 = match data.len() % 8 {
            2 => 0x03,
            4 => 0x0F,
            5 => 0x01,
            7 => 0x07,
            _ => 0x00,
        };
        data.last()
            .is_none_or(|c| self.decode_char(*c) & unused == 0)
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
}

impl Debug for Base32 {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Base32")
            .field("alphabet", &self.alphabet)
            .field("case", &self.case)
            .field("padding", &self.padding.map(|p| p as char))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::base_32::{Alphabet, Base32, Case};

    /// The configs to test: both alphabets in both cases, with & without padding.
    const CONFIGS: [Base32; 4] = [
        Base32::STANDARD,
        Base32::HEX,
        Base32::new(Alphabet::Standard, Case::Lower, None).unwrap(),
        Base32::new(Alphabet::Hex, Case::Lower, Some(b'#')).unwrap(),
    ];

    #[test]
    fn new() {
        let test_cases: &[(Option<u8>, bool)] = &[
            (None, true),
            (Some(b'='), true),
            (Some(b'#'), true),
            // the padding must be ASCII punctuation
            (Some(b'A'), false),
            (Some(b'2'), false),
            (Some(b' '), false),
            (Some(0x80), false),
        ];
        for (padding, expected) in test_cases {
            for alphabet in [Alphabet::Standard, Alphabet::Hex] {
                let result: Option<Base32> = Base32::new(alphabet, Case::Upper, *padding);
                assert_eq!(
                    result.is_some(),
                    *expected,
                    "alphabet={alphabet:?} padding={padding:?}"
                );
            }
        }
        let standard: Option<Base32> = Base32::new(Alphabet::Standard, Case::Upper, Some(b'='));
        assert_eq!(standard, Some(Base32::STANDARD));
        let hex: Option<Base32> = Base32::new(Alphabet::Hex, Case::Upper, Some(b'='));
        assert_eq!(hex, Some(Base32::HEX));
        assert_eq!(Base32::default(), Base32::STANDARD);
    }

    /// Every config `new` accepts must encode as ASCII, since `encode_as_string` relies on it for its `unsafe`.
    #[test]
    #[cfg(feature = "alloc")]
    fn every_config_encodes_as_ascii() {
        let data: Vec<u8> = (0u8..=255).collect();
        for alphabet in [Alphabet::Standard, Alphabet::Hex] {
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
    fn encoded_len_decoded_len() {
        for len in 0..=20 {
            let data: Vec<u8> = vec![0xA5; len];
            for base_32 in CONFIGS {
                let encoded_len: usize = base_32.encoded_len(&data);
                let mut target: Vec<u8> = vec![0; encoded_len];
                assert_eq!(
                    base_32.encode_to_slice(&data, &mut target).unwrap(),
                    encoded_len
                );
                assert_eq!(
                    base_32.decoded_len(&target).unwrap(),
                    len,
                    "base_32={base_32:?} len={len}"
                );
            }
        }
    }

    #[test]
    fn encode_to_slice() {
        let mut target: [u8; 10] = [0xA5; 10];
        assert_eq!(
            Base32::STANDARD
                .encode_to_slice(b"\xFF", &mut target)
                .unwrap(),
            8
        );
        assert_eq!(&target, b"74======\xA5\xA5");

        let result: Result<usize, Error> =
            Base32::STANDARD.encode_to_slice(b"\xFF\xFF\xFF\xFF\xFF\xFF", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decode_to_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            Base32::STANDARD
                .decode_to_slice("777Q====", &mut target)
                .unwrap(),
            2
        );
        assert_eq!(&target, b"\xFF\xFF\xA5");

        let test_cases: &[&str] = &["A", "AAA", "AAAAAA", "AAAAAAAAA", "A======", "AAA====="];
        for data in test_cases {
            let result: Result<usize, Error> = Base32::STANDARD.decode_to_slice(data, &mut target);
            assert!(
                matches!(result, Err(Error::InvalidEncodedData { .. })),
                "data={data}"
            );
        }

        let result: Result<usize, Error> = Base32::STANDARD.decode_to_slice("AAAAAAA", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn is_valid_is_canonical() {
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
            // the unused bits of the last char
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
        let lower: Base32 = Base32::new(Alphabet::Standard, Case::Lower, None).unwrap();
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
    fn is_valid_every_byte() {
        // Every byte value at a few positions of a few blocks of data.
        for b in 0u8..=255 {
            let valid: bool = b.is_ascii_digit() || (b | 0x20).wrapping_sub(b'a') < 22;
            for len in (8..=200).step_by(8) {
                for i in [0, len / 2, len - 3] {
                    let data: Vec<u8> = (0..len).map(|j| if i == j { b } else { b'0' }).collect();
                    assert_eq!(
                        Base32::HEX.is_valid(&data),
                        valid,
                        "b={b:#04X} len={len} i={i}"
                    );
                }
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encode_as_string_decode_as_vec() {
        assert_eq!(Base32::STANDARD.encode_as_string(b"Hello"), "JBSWY3DP");
        assert_eq!(Base32::HEX.encode_as_string([0xFF]), "VS======");
        assert_eq!(
            Base32::STANDARD.decode_as_vec("JBSWY3DP").unwrap(),
            b"Hello"
        );
        assert_eq!(
            Base32::STANDARD.decode_as_vec("jbswy3dp").unwrap(),
            b"Hello"
        );
        assert_eq!(
            Base32::HEX.decode_as_vec(String::from("VS")).unwrap(),
            b"\xFF"
        );
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encode() {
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
        let lower: Base32 = Base32::new(Alphabet::Hex, Case::Lower, None).unwrap();
        crate::test::test_string_encoder(&lower, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decode() {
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
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trip() {
        for base_32 in CONFIGS {
            crate::test::test_round_trip(&base_32, &base_32, 200);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validate() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("AA======", true),
            ("AA=====", false),
            ("A", false),
        ];
        crate::test::test_validator(&Base32::STANDARD, test_cases);
    }
}
