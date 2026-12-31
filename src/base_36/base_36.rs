#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_36::values::VALUES;
use crate::util::{RadixCoder, all, first_other_case};
use crate::{Case, Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// Responsible for encoding, decoding and validating base-36 data, like short IDs that ignore case.
///
/// # Case
/// The case only applies to encoding and `is_canonical`.
///
/// Decoding and `is_valid` accept either case.
///
/// # Encoding
/// - Each leading zero byte is encoded as the zero char.
/// - The other bytes are encoded as one big number.
///
/// # Speed
/// - The time to encode or decode the big number grows with the square of its length.
/// - So base-36 is meant for short data.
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
/// use enc::base_36::Base36;
///
/// assert_eq!(Base36::LOWER.encode_as_string(b"\x00\x00\xFF"), "0073");
/// assert_eq!(Base36::UPPER.encode_as_string(b"Hi"), "EAX");
/// assert_eq!(Base36::LOWER.decode_as_vec("eax")?, b"Hi");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Base36 {
    case: Case,
}

impl Base36 {
    //! Constants

    /// The lowercase config with `0-9` and `a-z`. (the default)
    pub const LOWER: Self = Self::new(Case::Lower);

    /// The uppercase config with `0-9` and `A-Z`.
    pub const UPPER: Self = Self::new(Case::Upper);
}

impl Base36 {
    //! Construction

    /// Creates a base-36 config with the `case`.
    #[must_use]
    pub const fn new(case: Case) -> Self {
        Self { case }
    }
}

impl Default for Base36 {
    fn default() -> Self {
        Self::LOWER
    }
}

impl Base36 {
    //! Properties

    /// Gets the case.
    #[must_use]
    pub const fn case(&self) -> Case {
        self.case
    }

    /// Gets the 36 chars in the case of this config, indexed by value.
    #[inline(always)]
    const fn chars(&self) -> &'static [u8; 36] {
        match self.case {
            Case::Upper => b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ",
            Case::Lower => b"0123456789abcdefghijklmnopqrstuvwxyz",
        }
    }

    /// Gets the radix coder of the case.
    #[inline(always)]
    fn coder(&self) -> RadixCoder<36> {
        RadixCoder::new(self.chars(), &VALUES)
    }
}

impl Base36 {
    //! Encoding

    /// Gets an upper bound of the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    ///
    /// # Note
    /// - The bound is about 1% over the longest encoding of data this long.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        RadixCoder::<36>::max_digits(len)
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
        // SAFETY: The chars are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The chars are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Base36 {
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

impl Base36 {
    //! Validation

    /// Checks if the `data` has only chars of this config, in either case.
    ///
    /// # Note
    /// - The chars are checked with ranges, which vectorize.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        all(data.as_ref(), |c| {
            self.is_digit(c) | ((c | 0x20).wrapping_sub(b'a') < 26)
        })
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
    /// Canonical data is valid and in the case of this config.
    /// It is exactly what the encoding produces, so it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        let letter: u8 = self.chars()[10];
        all(data.as_ref(), |c| {
            self.is_digit(c) | (c.wrapping_sub(letter) < 26)
        })
    }

    /// Checks if the `data` is canonical, like `is_canonical`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` isn't canonical.
    ///
    /// With `alloc` enabled, the error has the reason of `validate`.
    /// Or else it names the first letter in the other case.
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
    /// Or else it names the first letter in the other case.
    #[cold]
    #[inline(never)]
    fn non_canonical_error(&self, data: &[u8]) -> Error {
        if self.is_valid(data) {
            first_other_case(data, self.case)
        } else {
            self.coder().invalid_error(data)
        }
    }

    /// Checks if `c` is a decimal digit.
    #[inline(always)]
    const fn is_digit(&self, c: u8) -> bool {
        c.wrapping_sub(b'0') < 10
    }
}

impl Encoder for Base36 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base36::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base36::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base36::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base36::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base36 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base36::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base36::encode_as_string(self, data)
    }
}

impl Decoder for Base36 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Base36::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base36::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base36::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base36::decode_as_vec(self, data)
    }
}

impl Validator for Base36 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base36::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base36::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base36::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base36::validate_canonical(self, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::INVALID_DIGIT;

    #[test]
    fn builds_each_constant() {
        const LEN: usize = Base36::LOWER.encoded_len_for(32);
        assert_eq!(LEN, Base36::LOWER.encoded_len([0xFF; 32]));
        assert_eq!(Base36::LOWER.encoded_len_for(0), 0);
        assert_eq!(Base36::default(), Base36::LOWER);
        assert_eq!(Base36::LOWER, Base36::new(Case::Lower));
        assert_eq!(Base36::UPPER, Base36::new(Case::Upper));
        assert_eq!(Base36::LOWER.case(), Case::Lower);
        assert_eq!(Base36::UPPER.case(), Case::Upper);
        assert_eq!(format!("{:?}", Base36::UPPER), "Base36 { case: Upper }");
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
        let test_cases: &[(&[u8], usize, &str, usize)] = &[
            // (data, encoded_len, encoded, decoded_len)
            (b"", 0, "", 0),
            (b"\x00", 1, "0", 1),
            (b"\x00\x00\xFF", 4, "0073", 4),
            (b"\xFF", 2, "73", 2),
            (
                &[0xFF; 32],
                50,
                "6dp5qcb22im238nr3wvp0ic7q99w035jmy2iw7i6n43d37jtof",
                33,
            ),
        ];
        for (data, encoded_len, encoded, decoded_len) in test_cases {
            assert_eq!(
                Base36::LOWER.encoded_len(data),
                *encoded_len,
                "data={data:?}"
            );
            assert_eq!(
                Base36::LOWER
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
        let result: Result<usize, Error> = Base36::UPPER.encode_to_slice(b"\x00#", &mut target);
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(&target, b"0Z\xA5\xA5");

        let result: Result<usize, Error> =
            Base36::LOWER.encode_to_slice(b"\x00\xFF", &mut target[..2]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        let result: Result<usize, Error> = Base36::LOWER.decode_to_slice("073", &mut target);
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(&target, b"\x00\xFF\xA5");

        let result: Result<usize, Error> = Base36::LOWER.decode_to_slice("073", &mut target[..1]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool, bool)] = &[
            // (data, is_valid, lower is_canonical, upper is_canonical)
            ("", true, true, true),
            ("0123456789", true, true, true),
            ("abcdefghijklmnopqrstuvwxyz", true, true, false),
            ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", true, false, true),
            ("aZ", true, false, false),
            ("-", false, false, false),
            ("{", false, false, false),
            ("@", false, false, false),
            ("`", false, false, false),
            (" 0", false, false, false),
            ("你", false, false, false),
        ];
        for (data, valid, lower, upper) in test_cases {
            assert_eq!(Base36::LOWER.is_valid(data), *valid, "data={data:?}");
            assert_eq!(Base36::UPPER.is_valid(data), *valid, "data={data:?}");
            assert_eq!(Base36::LOWER.is_canonical(data), *lower, "data={data:?}");
            assert_eq!(Base36::UPPER.is_canonical(data), *upper, "data={data:?}");
        }
    }

    #[test]
    fn checks_every_byte() {
        for c in 0u8..=255 {
            let valid: bool = VALUES[c as usize] != INVALID_DIGIT;
            for base_36 in [Base36::LOWER, Base36::UPPER] {
                assert_eq!(
                    base_36.is_valid([c]),
                    valid,
                    "base_36={base_36:?} c={c:#04X}"
                );
                assert_eq!(
                    base_36.is_canonical([c]),
                    valid && base_36.chars().contains(&c),
                    "base_36={base_36:?} c={c:#04X}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        let test_cases: &[(Base36, &str)] = &[
            (Base36::LOWER, "fg3h7vqw7een6jwwnzmp"),
            (Base36::UPPER, "FG3H7VQW7EEN6JWWNZMP"),
        ];
        for (base_36, encoded) in test_cases {
            assert_eq!(
                base_36.encode_as_string(b"Hello, World!"),
                *encoded,
                "base_36={base_36:?}"
            );
            for base_36 in [Base36::LOWER, Base36::UPPER] {
                assert_eq!(
                    base_36.decode_as_vec(encoded).expect("the data is valid"),
                    b"Hello, World!",
                    "base_36={base_36:?} encoded={encoded}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"\x00", "0"),
            (b"\x00\x00", "00"),
            (b"#", "z"),
            (b"$", "10"),
            (b"\x00\x00\xFF", "0073"),
            (b"Hello, World!", "fg3h7vqw7een6jwwnzmp"),
            (
                b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E\x0F",
                "0avh9he7dy896m08s18udxr",
            ),
        ];
        crate::test::test_string_encoder(&Base36::LOWER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("0", b"\x00"),
            ("00", b"\x00\x00"),
            ("z", b"#"),
            ("Z", b"#"),
            ("10", b"$"),
            ("0073", b"\x00\x00\xFF"),
            ("fg3h7vqw7een6jwwnzmp", b"Hello, World!"),
            ("FG3H7VQW7EEN6JWWNZMP", b"Hello, World!"),
            ("Fg3h7vqw7EEN6jwwnzmp", b"Hello, World!"),
        ];
        crate::test::test_decoder(&Base36::LOWER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        for base_36 in [Base36::LOWER, Base36::UPPER] {
            crate::test::test_round_trip(&base_36, &base_36, 100);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] = &[("", true), ("fG3h", true), ("-", false)];
        crate::test::test_validator(&Base36::LOWER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"1Z!", Some(2), "invalid char '!'"),
            (b"1Za", Some(2), "not canonical: lowercase char 'a'"),
        ];
        crate::test::test_non_canonical_reasons(&Base36::UPPER, test_cases);

        let test_cases: &[(&[u8], bool)] = &[(b"", true), (b"1ZA", true), (b"1zA", false)];
        crate::test::test_canonical(&Base36::UPPER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"ab-c", Some(2), "invalid char '-'"),
            (b"ab\xC3\xA9", Some(2), "invalid byte 0xC3"),
        ];
        crate::test::test_invalid_reasons(&Base36::LOWER, test_cases);
    }
}
