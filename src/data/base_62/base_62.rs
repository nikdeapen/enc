use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_62::Alphabet;
use crate::data::base_62::decode::max_bytes;
use crate::data::base_62::encode::max_digits;
use crate::data::util::{all, as_uninit, decode_radix, encode_radix, invalid_char};
use crate::{Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding & validating base-62 data, like short IDs in URLs.
///
/// # Config
/// The alphabet is configurable.
///
/// # Encoding
/// Each leading zero byte is encoded as the zero char, & the other bytes are encoded as one big number.
///
/// The big number takes time that grows with the square of its length, so base-62 is meant for short data.
///
/// # Lengths
/// The encoded & decoded lengths are only known once the data is coded, so `encoded_len` & `decoded_len` are upper bounds.
///
/// # Validation
/// Decoding does not validate the data, so invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Base62 {
    alphabet: Alphabet,
}

impl Base62 {
    //! Constants

    /// The standard config: `0-9`, `A-Z` & `a-z`. (the default)
    pub const STANDARD: Self = Self::new(Alphabet::Standard);

    /// The inverted config: `0-9`, `a-z` & `A-Z`.
    pub const INVERTED: Self = Self::new(Alphabet::Inverted);
}

impl Base62 {
    //! Construction

    /// Creates a base-62 config with the `alphabet`.
    pub const fn new(alphabet: Alphabet) -> Self {
        Self { alphabet }
    }
}

impl Default for Base62 {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Base62 {
    //! Properties

    /// Gets the alphabet.
    pub const fn alphabet(&self) -> Alphabet {
        self.alphabet
    }
}

impl Base62 {
    //! Encoding

    /// Gets an upper bound of the length of the encoded `data`.
    ///
    /// # Note
    /// - The bound is about 1% over the longest encoding of data this long.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        let data: &[u8] = data.as_ref();
        let zeros: usize = data.iter().take_while(|b| **b == 0).count();
        zeros.saturating_add(max_digits(data.len() - zeros))
    }

    /// Encodes the `data` into the `target` slice.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the encoded length.
    ///
    /// # Note
    /// - A `target` as long as the `encoded_len` always has room.
    /// - A `target` that is too short can be partly written.
    pub fn encode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        // SAFETY: The encoding only writes initialized bytes.
        let target: &mut [MaybeUninit<u8>] = unsafe { as_uninit(target) };
        encode_radix(self.alphabet.chars(), data.as_ref(), target).ok_or(InsufficientTargetSpace)
    }

    /// Appends the encoded `data` to the `target` vec.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let data: &[u8] = data.as_ref();
        let max_len: usize = self.encoded_len(data);
        target.reserve(max_len);
        self.encode_to_spare(data, max_len, target)
    }

    /// Encodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let max_len: usize = self.encoded_len(data);
        let mut vec: Vec<u8> = Vec::with_capacity(max_len);
        self.encode_to_spare(data, max_len, &mut vec);
        vec
    }

    /// Encodes the `data` into the spare capacity of the `target`, which has room for the `max_len`.
    ///
    /// Returns the length of the encoded `data`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn encode_to_spare(&self, data: &[u8], max_len: usize, target: &mut Vec<u8>) -> usize {
        let tail: &mut [MaybeUninit<u8>] = &mut target.spare_capacity_mut()[..max_len];
        // The tail holds the upper bound of the length, so the encoding always has room.
        let encoded_len: usize = encode_radix(self.alphabet.chars(), data, tail).unwrap_or(0);
        // SAFETY: The encoding wrote the first `encoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
        encoded_len
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any string that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The chars of an alphabet are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any string that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The chars of an alphabet are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Base62 {
    //! Decoding

    /// Gets an upper bound of the length of the decoded `data`.
    ///
    /// # Note
    /// - The bound is about 1% over the longest decoding of data this long.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        let data: &[u8] = data.as_ref();
        let zeros: usize = data.iter().take_while(|c| **c == self.zero_char()).count();
        zeros + max_bytes(data.len() - zeros)
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    ///
    /// # Note
    /// - A `target` as long as the `decoded_len` always has room.
    /// - A `target` that is too short can be partly written.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        // SAFETY: The decoding only writes initialized bytes.
        let target: &mut [MaybeUninit<u8>] = unsafe { as_uninit(target) };
        decode_radix::<62>(
            self.alphabet.values(),
            self.zero_char(),
            data.as_ref(),
            target,
        )
        .ok_or(InsufficientTargetSpace)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let data: &[u8] = data.as_ref();
        let max_len: usize = self.decoded_len(data);
        target.reserve(max_len);
        self.decode_to_spare(data, max_len, target)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let max_len: usize = self.decoded_len(data);
        let mut vec: Vec<u8> = Vec::with_capacity(max_len);
        self.decode_to_spare(data, max_len, &mut vec);
        vec
    }

    /// Decodes the `data` into the spare capacity of the `target`, which has room for the `max_len`.
    ///
    /// Returns the length of the decoded `data`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(&self, data: &[u8], max_len: usize, target: &mut Vec<u8>) -> usize {
        let tail: &mut [MaybeUninit<u8>] = &mut target.spare_capacity_mut()[..max_len];
        // The tail holds the upper bound of the length, so the decoding always has room.
        let decoded_len: usize =
            decode_radix::<62>(self.alphabet.values(), self.zero_char(), data, tail).unwrap_or(0);
        // SAFETY: The decoding wrote the first `decoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        decoded_len
    }

    /// Gets the char of the `0` digit, which encodes a leading zero byte.
    #[inline(always)]
    fn zero_char(&self) -> u8 {
        self.alphabet.chars()[0]
    }
}

impl Base62 {
    //! Validation

    /// Checks if the `data` is valid: chars of this config.
    ///
    /// # Note
    /// - Each alphabet has the 62 ASCII alphanumeric chars, so the chars are checked with ranges, which vectorize.
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        all(data.as_ref(), |c| c.is_ascii_alphanumeric())
    }

    /// Checks if the `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid, with the first invalid char when `alloc` is enabled.
    pub fn validate(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(self.invalid_error(data))
        }
    }

    /// Checks if the `data` is canonical, which is the same as valid, since the encoding produces all valid data.
    ///
    /// Canonical data is exactly what the encoding produces, so it round-trips byte for byte.
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        self.is_valid(data)
    }

    /// Creates a decoder that checks the data with `validate` before decoding it.
    pub const fn validated(self) -> Validated<Self> {
        Validated::new(self)
    }

    /// Creates the error for the invalid `data`: its first invalid char.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        match data.iter().position(|c| !self.is_valid([*c])) {
            Some(index) => invalid_char(data, index),
            None => Error::invalid_encoded_data(),
        }
    }
}

impl Encoder for Base62 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base62::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base62::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base62::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base62::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base62 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base62::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base62::encode_as_string(self, data)
    }
}

impl Decoder for Base62 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Ok(Base62::decoded_len(self, data))
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base62::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Ok(Base62::decode_to_vec(self, data, target))
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(Base62::decode_as_vec(self, data))
    }
}

impl Validator for Base62 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base62::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base62::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base62::validate(self, data)
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::base_62::{Alphabet, Base62};
    use crate::data::util::INVALID_DIGIT;

    #[test]
    fn constants() {
        assert_eq!(Base62::default(), Base62::STANDARD);
        assert_eq!(Base62::STANDARD.alphabet(), Alphabet::Standard);
        assert_eq!(Base62::INVERTED.alphabet(), Alphabet::Inverted);
        assert_eq!(
            format!("{:?}", Base62::STANDARD),
            "Base62 { alphabet: Standard }"
        );
    }

    #[test]
    fn encoded_len_decoded_len() {
        let test_cases: &[(&[u8], usize, &str, usize)] = &[
            // (data, encoded_len, encoded, decoded_len)
            (b"", 0, "", 0),
            (b"\x00", 1, "0", 1),
            (b"\x00\x00\xFF", 4, "0047", 4),
            (b"\xFF", 2, "47", 2),
            (
                &[0xFF; 32],
                44,
                "yhjskwdA6OZ1AL1YmHWZWm8LLG7HjnuCA2j5rOw8Xp1",
                33,
            ),
        ];
        for (data, encoded_len, encoded, decoded_len) in test_cases {
            assert_eq!(
                Base62::STANDARD.encoded_len(data),
                *encoded_len,
                "data={data:?}"
            );
            assert_eq!(
                Base62::STANDARD.decoded_len(encoded),
                *decoded_len,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encode_to_slice() {
        let mut target: [u8; 4] = [0xA5; 4];
        let result: Result<usize, Error> =
            Base62::STANDARD.encode_to_slice(b"\x00\xFF", &mut target);
        assert!(matches!(result, Ok(3)), "result={result:?}");
        assert_eq!(&target, b"047\xA5");

        let result: Result<usize, Error> =
            Base62::STANDARD.encode_to_slice(b"\x00\xFF", &mut target[..2]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn decode_to_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        let result: Result<usize, Error> = Base62::STANDARD.decode_to_slice("047", &mut target);
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(&target, b"\x00\xFF\xA5");

        let result: Result<usize, Error> =
            Base62::STANDARD.decode_to_slice("047", &mut target[..1]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn is_valid_is_canonical() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("0", true),
            (
                "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz",
                true,
            ),
            ("-", false),
            ("_", false),
            ("+", false),
            (" 0", false),
            ("你", false),
        ];
        for (data, valid) in test_cases {
            assert_eq!(Base62::STANDARD.is_valid(data), *valid, "data={data:?}");
            assert_eq!(Base62::STANDARD.is_canonical(data), *valid, "data={data:?}");
        }
    }

    #[test]
    fn is_valid_every_byte() {
        for base_62 in [Base62::STANDARD, Base62::INVERTED] {
            for c in 0u8..=255 {
                let valid: bool = base_62.alphabet().values()[c as usize] != INVALID_DIGIT;
                assert_eq!(
                    base_62.is_valid([c]),
                    valid,
                    "base_62={base_62:?} c={c:#04X}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encode_as_string_decode_as_vec() {
        let test_cases: &[(Base62, &str)] = &[
            (Base62::STANDARD, "1wJfrzvdbtXUOlUjUf"),
            (Base62::INVERTED, "1WjFRZVDBTxuoLuJuF"),
        ];
        for (base_62, encoded) in test_cases {
            assert_eq!(
                base_62.encode_as_string(b"Hello, World!"),
                *encoded,
                "base_62={base_62:?}"
            );
            assert_eq!(
                base_62.decode_as_vec(encoded),
                b"Hello, World!",
                "base_62={base_62:?}"
            );
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encode() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"\x00", "0"),
            (b"\x00\x00", "00"),
            (b"\x01", "1"),
            (b"=", "z"),
            (b">", "10"),
            (b"\x00\x00\xFF", "0047"),
            (b"Hello, World!", "1wJfrzvdbtXUOlUjUf"),
            (
                b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E\x0F",
                "0SYW7RiJxkEgOGusQGwp",
            ),
        ];
        crate::test::test_string_encoder(&Base62::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decode() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("0", b"\x00"),
            ("00", b"\x00\x00"),
            ("z", b"="),
            ("10", b">"),
            ("0047", b"\x00\x00\xFF"),
            ("1wJfrzvdbtXUOlUjUf", b"Hello, World!"),
        ];
        crate::test::test_decoder(&Base62::STANDARD, test_cases);

        let test_cases: &[(&str, &[u8])] = &[("Z", b"="), ("1WjFRZVDBTxuoLuJuF", b"Hello, World!")];
        crate::test::test_decoder(&Base62::INVERTED, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trip() {
        for base_62 in [Base62::STANDARD, Base62::INVERTED] {
            crate::test::test_round_trip(&base_62, &base_62, 100);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validate() {
        let test_cases: &[(&str, bool)] = &[("", true), ("1wJf", true), ("-", false)];
        crate::test::test_validator(&Base62::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn invalid_reasons() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"1wJ-f", "invalid char '-' at index 3"),
            (b"1w\x00", "invalid byte 0x00 at index 2"),
        ];
        crate::test::test_invalid_reasons(&Base62::STANDARD, test_cases);
    }
}
