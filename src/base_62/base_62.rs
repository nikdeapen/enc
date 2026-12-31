#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_62::Alphabet;
use crate::util::{RadixCoder, all};
use crate::{Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// Responsible for encoding, decoding and validating base-62 data, like short IDs in URLs.
///
/// # Config
/// The alphabet is configurable.
///
/// # Encoding
/// - Each leading zero byte is encoded as the zero char.
/// - The other bytes are encoded as one big number.
///
/// # Speed
/// - The time to encode or decode the big number grows with the square of its length.
/// - So base-62 is meant for short data.
/// - Limit the length of untrusted data before decoding it. Validation doesn't limit it.
///
/// # Lengths
/// The lengths are only known once the data is coded.
/// So `encoded_len` and `decoded_len` are upper bounds.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::base_62::{Alphabet, Base62};
///
/// assert_eq!(Base62::STANDARD.encode_as_string(b"Hi"), "4oz");
/// assert_eq!(Base62::new(Alphabet::Inverted).encode_as_string(b"Hi"), "4OZ");
/// assert_eq!(Base62::STANDARD.decode_as_vec("4oz")?, b"Hi");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Base62 {
    alphabet: Alphabet,
}

impl Base62 {
    //! Constants

    /// The standard config with `0-9`, `A-Z` and `a-z`. (the default)
    pub const STANDARD: Self = Self::new(Alphabet::Standard);

    /// The inverted config with `0-9`, `a-z` and `A-Z`.
    pub const INVERTED: Self = Self::new(Alphabet::Inverted);
}

impl Base62 {
    //! Construction

    /// Creates a base-62 config with the `alphabet`.
    #[must_use]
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
    #[must_use]
    pub const fn alphabet(&self) -> Alphabet {
        self.alphabet
    }

    /// Gets the radix coder of the alphabet.
    #[inline(always)]
    fn coder(&self) -> RadixCoder<62> {
        RadixCoder::new(self.alphabet.chars(), self.alphabet.values())
    }
}

impl Base62 {
    //! Encoding

    /// Gets an upper bound of the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    ///
    /// # Note
    /// - The bound is about 1% over the longest encoding of data this long.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        RadixCoder::<62>::max_digits(len)
    }

    /// Gets an upper bound of the length of the encoded `data`.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    ///
    /// # Note
    /// - The bound is about 1% over the longest encoding of data this long.
    #[must_use]
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        self.coder().encoded_len(data.as_ref())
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
        self.coder().encode_to_slice(data.as_ref(), target)
    }

    /// Appends the encoded `data` to the `target` vec.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        self.coder().encode_to_vec(data.as_ref(), target)
    }

    /// Encodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        self.coder().encode_as_vec(data.as_ref())
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The chars of an alphabet are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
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
    /// - This never fails, since any data decodes.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        Ok(self.coder().decoded_len(data.as_ref()))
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
        self.coder().decode_to_slice(data.as_ref(), target)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    ///
    /// # Note
    /// - This never fails, since any data decodes.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        Ok(self.coder().decode_to_vec(data.as_ref(), target))
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    ///
    /// # Note
    /// - This never fails, since any data decodes.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        Ok(self.coder().decode_as_vec(data.as_ref()))
    }
}

impl Base62 {
    //! Validation

    /// Checks if the `data` has only chars of this config.
    ///
    /// # Note
    /// - Each alphabet has all the ASCII alphanumeric chars.
    /// - So the chars are checked with ranges, which vectorize.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        all(data.as_ref(), |c| c.is_ascii_alphanumeric())
    }

    /// Checks if the `data` is valid, like `is_valid`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// With `alloc` enabled, the error names the first invalid char.
    pub fn validate(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(self.coder().invalid_error(data))
        }
    }

    /// Checks if the `data` is canonical.
    ///
    /// This is the same as valid, since the encoding produces all valid data.
    ///
    /// Canonical data is exactly what the encoding produces, so it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        self.is_valid(data)
    }

    /// Checks if the `data` is canonical, like `is_canonical`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid, like `validate`.
    ///
    /// Valid data is canonical.
    pub fn validate_canonical(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        self.validate(data)
    }

    /// Creates a decoder that checks the data with `validate` before decoding it.
    #[must_use]
    pub const fn validated(self) -> Validated<Self> {
        Validated::new(self)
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
        Base62::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base62::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base62::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base62::decode_as_vec(self, data)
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

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base62::validate_canonical(self, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::INVALID_DIGIT;

    #[test]
    fn builds_each_constant() {
        const LEN: usize = Base62::STANDARD.encoded_len_for(32);
        assert_eq!(LEN, Base62::STANDARD.encoded_len([0xFF; 32]));
        assert_eq!(Base62::STANDARD.encoded_len_for(0), 0);
        assert_eq!(Base62::default(), Base62::STANDARD);
        assert_eq!(Base62::STANDARD.alphabet(), Alphabet::Standard);
        assert_eq!(Base62::INVERTED.alphabet(), Alphabet::Inverted);
        assert_eq!(
            format!("{:?}", Base62::STANDARD),
            "Base62 { alphabet: Standard }"
        );
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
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
                Base62::STANDARD
                    .decoded_len(encoded)
                    .expect("the data is valid"),
                *decoded_len,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encodes_to_a_slice() {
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
    fn decodes_to_a_slice() {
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
    fn checks_if_data_is_valid_and_canonical() {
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
    fn checks_every_byte() {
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
    fn encodes_as_a_string_and_decodes_as_a_vec() {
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
                base_62.decode_as_vec(encoded).expect("the data is valid"),
                b"Hello, World!",
                "base_62={base_62:?}"
            );
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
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
    fn decodes_the_test_vectors() {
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
    fn round_trips_random_data() {
        for base_62 in [Base62::STANDARD, Base62::INVERTED] {
            crate::test::test_round_trip(&base_62, &base_62, 100);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] = &[("", true), ("1wJf", true), ("-", false)];
        crate::test::test_validator(&Base62::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[(b"2g!", Some(2), "invalid char '!'")];
        crate::test::test_non_canonical_reasons(&Base62::STANDARD, test_cases);

        let test_cases: &[(&[u8], bool)] = &[(b"", true), (b"2g", true), (b"2g!", false)];
        crate::test::test_canonical(&Base62::STANDARD, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"1wJ-f", Some(3), "invalid char '-'"),
            (b"1w\x00", Some(2), "invalid byte 0x00"),
        ];
        crate::test::test_invalid_reasons(&Base62::STANDARD, test_cases);
    }
}
