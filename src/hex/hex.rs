use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::IncrementalEncoder;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::hex::decode::decode;
use crate::hex::encode::encode;
use crate::util::{all, as_uninit, first_other_case, invalid_char, invalid_len};
use crate::{Case, Decoder, Encoder, Error, IncrementalDecoder, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// Responsible for encoding, decoding and validating hexadecimal data.
///
/// # Case
/// The case only applies to encoding and `is_canonical`.
///
/// Decoding and `is_valid` accept either case.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::hex::Hex;
///
/// assert_eq!(Hex::UPPER.encode_as_string(b"\xCA\xFE"), "CAFE");
/// assert_eq!(Hex::LOWER.decode_as_vec("CaFe")?, b"\xCA\xFE");
/// assert!(Hex::LOWER.is_valid("CAFE"));
/// assert!(!Hex::LOWER.is_canonical("CAFE"));
/// assert_eq!(Hex::LOWER.encode_byte(0xCA), *b"ca");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Hex {
    case: Case,
}

impl Hex {
    //! Constants

    /// The lowercase hex config. (the default)
    pub const LOWER: Self = Self::new(Case::Lower);

    /// The uppercase hex config.
    pub const UPPER: Self = Self::new(Case::Upper);
}

impl Hex {
    //! Construction

    /// Creates a hex config with the `case`.
    #[must_use]
    pub const fn new(case: Case) -> Self {
        Self { case }
    }
}

impl Default for Hex {
    fn default() -> Self {
        Self::LOWER
    }
}

impl Hex {
    //! Properties

    /// Gets the case.
    #[must_use]
    pub const fn case(&self) -> Case {
        self.case
    }

    /// Gets the hex chars.
    #[inline(always)]
    pub(crate) const fn chars(&self) -> &'static [u8; 16] {
        match self.case {
            Case::Upper => b"0123456789ABCDEF",
            Case::Lower => b"0123456789abcdef",
        }
    }
}

impl Hex {
    //! Bytes

    /// Encodes the byte `b` as two hex chars.
    #[inline(always)]
    #[must_use]
    pub const fn encode_byte(&self, b: u8) -> [u8; 2] {
        let chars: &[u8; 16] = self.chars();
        [chars[(b >> 4) as usize], chars[(b & 0x0F) as usize]]
    }

    /// Decodes the two hex chars of the `pair` as a byte.
    ///
    /// # Note
    /// - The chars can be in either case.
    /// - Invalid chars decode to an unspecified byte without a panic.
    #[inline(always)]
    #[must_use]
    pub const fn decode_byte(&self, pair: [u8; 2]) -> u8 {
        (self.decode_nibble(pair[0]) << 4) | self.decode_nibble(pair[1])
    }

    /// Decodes the hex char `c` as a nibble.
    ///
    /// # Note
    /// - An invalid char decodes to an unspecified value without a panic.
    /// - The SIMD decoders compute the same value.
    /// - So invalid data decodes the same on every target.
    #[inline(always)]
    const fn decode_nibble(&self, c: u8) -> u8 {
        (c & 0x0F) + 9 * (c >> 6)
    }
}

impl Hex {
    //! Encoding

    /// Gets the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        len.saturating_mul(2)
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
        encode(*self, data, unsafe { as_uninit(target) });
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
        encode(*self, data, &mut target.spare_capacity_mut()[..encoded_len]);
        // SAFETY: The encoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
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
        let mut vec: Vec<u8> = Vec::with_capacity(self.encoded_len(data));
        self.encode_to_vec(data, &mut vec);
        vec
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The hex chars are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The hex chars are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Hex {
    //! Decoding

    /// Gets the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is odd.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        if data.len().is_multiple_of(2) {
            Ok(data.len() / 2)
        } else {
            Err(self.odd_len_error(data.len()))
        }
    }

    /// Creates the error for data with the odd `len`.
    #[cold]
    #[inline(never)]
    fn odd_len_error(&self, len: usize) -> Error {
        invalid_len("chars", len, format_args!("must be even"))
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is odd.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        let decoded_len: usize = self.decoded_len(data)?;
        let Some(target): Option<&mut [u8]> = target.get_mut(..decoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        decode(*self, data, unsafe { as_uninit(target) });
        Ok(decoded_len)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is odd.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        let decoded_len: usize = self.decoded_len(data)?;
        target.reserve(decoded_len);
        decode(*self, data, &mut target.spare_capacity_mut()[..decoded_len]);
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        Ok(decoded_len)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is odd.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        let mut vec: Vec<u8> = Vec::with_capacity(self.decoded_len(data)?);
        self.decode_to_vec(data, &mut vec)?;
        Ok(vec)
    }
}

impl Hex {
    //! Validation

    /// Checks if the `data` is valid.
    ///
    /// Valid data is an even number of hex chars in either case.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        data.len().is_multiple_of(2) && all(data, |c| self.is_char(c))
    }

    /// Checks if the `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// With `alloc` enabled, the error names the first invalid char or the odd length.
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
    /// Canonical data is valid and in the case of this config.
    ///
    /// It is exactly what the encoding produces, so it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        data.len().is_multiple_of(2) && all(data, |c| self.is_canonical_char(c))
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
            self.invalid_error(data)
        }
    }

    /// Creates the error for the invalid `data`.
    ///
    /// It names the first invalid char, or else the odd length.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        match data.iter().position(|c| !self.is_char(*c)) {
            Some(index) => invalid_char(data, index),
            None => self.odd_len_error(data.len()),
        }
    }

    /// Checks if `c` is a hex char in either case.
    #[inline(always)]
    pub(crate) const fn is_char(&self, c: u8) -> bool {
        self.is_digit(c) | ((c | 0x20).wrapping_sub(b'a') < 6)
    }

    /// Checks if `c` is a hex char in the case of this config.
    #[inline(always)]
    pub(crate) const fn is_canonical_char(&self, c: u8) -> bool {
        self.is_digit(c) | (c.wrapping_sub(self.chars()[10]) < 6)
    }

    /// Checks if `c` is a decimal digit.
    #[inline(always)]
    const fn is_digit(&self, c: u8) -> bool {
        c.wrapping_sub(b'0') < 10
    }
}

impl Encoder for Hex {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Hex::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Hex::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Hex::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Hex::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Hex {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Hex::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Hex::encode_as_string(self, data)
    }
}

impl Decoder for Hex {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Hex::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Hex::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Hex::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Hex::decode_as_vec(self, data)
    }
}

impl Validator for Hex {
    fn is_valid(&self, data: &[u8]) -> bool {
        Hex::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Hex::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Hex::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Hex::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl IncrementalEncoder for Hex {
    fn block_len(&self) -> usize {
        1
    }
}

impl IncrementalDecoder for Hex {
    fn decodable_len(&self, data: &[u8]) -> usize {
        data.len() & !1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_each_constant() {
        assert_eq!(Hex::default(), Hex::LOWER);
        assert_eq!(Hex::LOWER, Hex::new(Case::Lower));
        assert_eq!(Hex::UPPER, Hex::new(Case::Upper));
        assert_eq!(Hex::LOWER.case(), Case::Lower);
        assert_eq!(Hex::UPPER.case(), Case::Upper);
        assert_eq!(format!("{:?}", Hex::UPPER), "Hex { case: Upper }");
    }

    #[test]
    fn encodes_and_decodes_every_byte() {
        for b in 0u8..=255 {
            let lower: [u8; 2] = Hex::LOWER.encode_byte(b);
            let upper: [u8; 2] = Hex::UPPER.encode_byte(b);
            assert_eq!(lower, format!("{b:02x}").as_bytes(), "b={b:#04X}");
            assert_eq!(upper, format!("{b:02X}").as_bytes(), "b={b:#04X}");
            assert_eq!(Hex::LOWER.decode_byte(lower), b, "b={b:#04X}");
            assert_eq!(Hex::UPPER.decode_byte(upper), b, "b={b:#04X}");
            assert_eq!(
                Hex::LOWER.decode_byte([lower[0], upper[1]]),
                b,
                "b={b:#04X}"
            );
        }
    }

    #[test]
    fn decodes_every_pair_without_a_panic() {
        // Invalid chars decode to unspecified bytes.
        for high in 0u8..=255 {
            for low in 0u8..=255 {
                let _: u8 = Hex::LOWER.decode_byte([high, low]);
            }
        }
    }

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = Hex::LOWER.encoded_len_for(3);
        assert_eq!(LEN, 6);

        for len in (0..=20).chain([
            isize::MAX as usize,
            usize::MAX / 2 + 1,
            usize::MAX - 1,
            usize::MAX,
        ]) {
            let expected: u128 = len as u128 * 2;
            let expected: usize = expected.min(usize::MAX as u128) as usize;
            assert_eq!(Hex::LOWER.encoded_len_for(len), expected, "len={len}");
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 6] = [0xA5; 6];
        assert_eq!(
            Hex::LOWER
                .encode_to_slice(b"\xAB\x01", &mut target)
                .expect("the target is long enough"),
            4
        );
        assert_eq!(&target, b"ab01\xA5\xA5");

        let result: Result<usize, Error> =
            Hex::LOWER.encode_to_slice(b"\xAB\x01\x02\x03", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            Hex::LOWER
                .decode_to_slice("aB01", &mut target)
                .expect("the data is valid"),
            2
        );
        assert_eq!(&target, b"\xAB\x01\xA5");

        let result: Result<usize, Error> = Hex::LOWER.decode_to_slice("aB012", &mut target);
        assert!(matches!(result, Err(Error::InvalidEncodedData(_))));

        let result: Result<usize, Error> = Hex::LOWER.decode_to_slice("aB010203", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool, bool)] = &[
            // (data, is_valid, lower is_canonical, upper is_canonical)
            ("", true, true, true),
            ("0", false, false, false),
            ("0/", false, false, false),
            ("0:", false, false, false),
            ("0@", false, false, false),
            ("0G", false, false, false),
            ("0`", false, false, false),
            ("0g", false, false, false),
            ("0\u{FF}", false, false, false),
            ("01", true, true, true),
            ("012", false, false, false),
            ("0123456789", true, true, true),
            ("abcdef", true, true, false),
            ("ABCDEF", true, false, true),
            ("aBcDeF", true, false, false),
        ];
        for (data, valid, lower, upper) in test_cases {
            assert_eq!(Hex::LOWER.is_valid(data), *valid, "data={data:?}");
            assert_eq!(Hex::UPPER.is_valid(data), *valid, "data={data:?}");
            assert_eq!(Hex::LOWER.is_canonical(data), *lower, "data={data:?}");
            assert_eq!(Hex::UPPER.is_canonical(data), *upper, "data={data:?}");
        }
    }

    #[test]
    fn checks_every_byte() {
        // Every byte value at the first, middle and last positions of data of many lengths.
        for b in 0u8..=255 {
            for len in (2..=100).step_by(2) {
                for i in [0, len / 2, len - 1] {
                    check_byte_at(b, len, i);
                }
            }
        }
    }

    /// Checks [Hex::is_valid] and [Hex::is_canonical] with a byte at an index.
    ///
    /// # Note
    /// - The rest of the `len` chars are `0`.
    fn check_byte_at(b: u8, len: usize, i: usize) {
        let valid: bool = b.is_ascii_hexdigit();
        let canonical: bool = b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        let data: Vec<u8> = (0..len)
            .map(|j: usize| if i == j { b } else { b'0' })
            .collect();
        assert_eq!(
            Hex::LOWER.is_valid(&data),
            valid,
            "b={b:#04X} len={len} i={i}"
        );
        assert_eq!(
            Hex::LOWER.is_canonical(&data),
            canonical,
            "b={b:#04X} len={len} i={i}"
        );
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        assert_eq!(Hex::LOWER.encode_as_string(b"\xAB\x01"), "ab01");
        assert_eq!(Hex::UPPER.encode_as_string([0xAB, 0x01]), "AB01");
        assert_eq!(Hex::UPPER.encode_as_string(vec![0xAB, 0x01]), "AB01");
        assert_eq!(
            Hex::LOWER.decode_as_vec("aB01").expect("the data is valid"),
            b"\xAB\x01"
        );
        assert_eq!(
            Hex::LOWER
                .decode_as_vec(String::from("aB01"))
                .expect("the data is valid"),
            b"\xAB\x01"
        );
        assert!(Hex::LOWER.decode_as_vec("aB0").is_err());
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"\x01\x23\x45\x67\x89", "0123456789"),
            (b"\x10\x32\x54\x76\x98", "1032547698"),
            (b"\xAB\xCD\xEF", "abcdef"),
            (b"\xBA\xDC\xFE", "badcfe"),
        ];
        crate::test::test_string_encoder(&Hex::LOWER, test_cases);

        let test_cases: Vec<(&[u8], String)> = test_cases
            .iter()
            .map(|(data, expected): &(&[u8], &str)| (*data, expected.to_ascii_uppercase()))
            .collect();
        crate::test::test_string_encoder(&Hex::UPPER, test_cases.as_slice());
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("0123456789", b"\x01\x23\x45\x67\x89"),
            ("1032547698", b"\x10\x32\x54\x76\x98"),
            ("abcdef", b"\xAB\xCD\xEF"),
            ("ABCDEF", b"\xAB\xCD\xEF"),
            ("aBcDeF", b"\xAB\xCD\xEF"),
            ("BaDcFe", b"\xBA\xDC\xFE"),
        ];
        crate::test::test_decoder(&Hex::LOWER, test_cases);
        crate::test::test_decoder(&Hex::UPPER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        crate::test::test_round_trip(&Hex::LOWER, &Hex::LOWER, 200);
        crate::test::test_round_trip(&Hex::UPPER, &Hex::UPPER, 200);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] =
            &[("", true), ("aB01", true), ("aB0", false), ("aG", false)];
        crate::test::test_validator(&Hex::LOWER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"aB0", None, "invalid number of chars: 3 (must be even)"),
            (b"aBcd", Some(1), "not canonical: uppercase char 'B'"),
            (b"0123ABCD", Some(4), "not canonical: uppercase char 'A'"),
        ];
        crate::test::test_non_canonical_reasons(&Hex::LOWER, test_cases);

        let test_cases: &[(&[u8], bool)] = &[
            (b"", true),
            (b"0123abcd", true),
            (b"0123abcD", false),
            (b"aB0", false),
        ];
        crate::test::test_canonical(&Hex::LOWER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"aB0", None, "invalid number of chars: 3 (must be even)"),
            (b"aG01", Some(1), "invalid char 'G'"),
            (b"aG0", Some(1), "invalid char 'G'"),
            (b"aB0\xFF", Some(3), "invalid byte 0xFF"),
        ];
        crate::test::test_invalid_reasons(&Hex::LOWER, test_cases);
        let result: Result<Vec<u8>, Error> = Hex::LOWER.validated().decode_as_vec("aG01");
        let reason: Option<String> = result.err().map(|e: Error| e.to_string());
        assert_eq!(
            reason.as_deref(),
            Some("invalid encoded data at index 1: invalid char 'G'")
        );
    }

    #[test]
    #[cfg(feature = "dev")]
    fn codes_data_in_parts() {
        for hex in [Hex::LOWER, Hex::UPPER] {
            crate::test::test_incremental(&hex, 20);
        }
        let test_cases: &[&str] = &["", "a", "abc", "0g", "AbCdEf01"];
        crate::test::test_incremental_decoder(&Hex::LOWER, test_cases);
    }
}
