use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::IncrementalEncoder;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_45::decode::{INVALID, WEIGHTS, decode, decoded_len, group_sum, last_sum};
use crate::base_45::encode::{encode, encoded_len};
use crate::base_45::validate::is_valid;
use crate::util::{as_uninit, invalid_char, invalid_len, invalid_with};
use crate::{Decoder, Encoder, Error, IncrementalDecoder, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::Arguments;

/// Responsible for encoding, decoding and validating base-45 data from RFC 9285.
///
/// It is like the data in QR codes.
///
/// # Encoding
/// Each 2 bytes are encoded as 3 chars, and a last odd byte as 2 chars.
/// The least significant char is first.
///
/// The 45 chars are the chars of the alphanumeric mode of QR codes.
/// They are `0-9`, `A-Z` and ` $%*+-./:`.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::base_45::Base45;
///
/// assert_eq!(Base45.encode_as_string(b"AB"), "BB8");
/// assert_eq!(Base45.decode_as_vec("UJCLQE7W581")?, b"base-45");
///
/// // The 3 chars are 65,536, which is too big for 2 bytes.
/// assert!(!Base45.is_valid("GGW"));
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
pub struct Base45;

impl Base45 {
    //! Encoding

    /// Gets the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        encoded_len(len)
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
        let encoded_len: usize = encoded_len(data.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..encoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The encoding only writes initialized bytes.
        encode(data, unsafe { as_uninit(target) });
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
        let encoded_len: usize = encoded_len(data.len());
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
        let encoded_len: usize = encoded_len(data.len());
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
        encode(data, &mut target.spare_capacity_mut()[..encoded_len]);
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

impl Base45 {
    //! Decoding

    /// Gets the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is 1 more than a multiple of 3.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        let len: usize = data.as_ref().len();
        if len % 3 == 1 {
            Err(self.invalid_len_error(len))
        } else {
            Ok(decoded_len(len))
        }
    }

    /// Creates the error for data with the invalid `len`.
    #[cold]
    #[inline(never)]
    fn invalid_len_error(&self, len: usize) -> Error {
        let rule: Arguments = format_args!("can't be 1 more than a multiple of 3");
        invalid_len("chars", len, rule)
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is 1 more than a multiple of 3.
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
        decode(data, unsafe { as_uninit(target) });
        Ok(decoded_len)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is 1 more than a multiple of 3.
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
        self.decode_to_spare(data, decoded_len, target);
        Ok(decoded_len)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` length is 1 more than a multiple of 3.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        let decoded_len: usize = self.decoded_len(data)?;
        let mut vec: Vec<u8> = Vec::with_capacity(decoded_len);
        self.decode_to_spare(data, decoded_len, &mut vec);
        Ok(vec)
    }

    /// Decodes the `data` into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the `decoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(&self, data: &[u8], decoded_len: usize, target: &mut Vec<u8>) {
        decode(data, &mut target.spare_capacity_mut()[..decoded_len]);
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
    }
}

impl Base45 {
    //! Validation

    /// Checks if the `data` is valid.
    ///
    /// Valid data is groups of 3 chars with values that fit in 2 bytes.
    /// It may end with 2 chars with a value that fits in a byte.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid(data.as_ref())
    }

    /// Checks if the `data` is valid, like `is_valid`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// With `alloc` enabled, the error names the first invalid char or the length.
    /// It may instead name the first group that is too big.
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
    /// Canonical data is exactly what the encoding produces, so it round-trips byte for byte.
    /// This is the same as valid, since the encoding produces all valid data.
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

    /// Creates the error for the first problem of the first invalid group of the `data`.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        let error: Option<Error> = data
            .chunks(3)
            .enumerate()
            .find_map(|(i, group)| self.group_error(data, i * 3, group));
        debug_assert!(error.is_some(), "valid data has no error");
        error.unwrap_or_else(Error::invalid_encoded_data)
    }

    /// Creates the error for the `group` at the `start` of the `data`.
    ///
    /// There is an error if it has an invalid char, is too big, or is 1 last char.
    fn group_error(&self, data: &[u8], start: usize, group: &[u8]) -> Option<Error> {
        if let Some(i) = group
            .iter()
            .position(|c| WEIGHTS[0][*c as usize] == INVALID)
        {
            return Some(invalid_char(data, start + i));
        }
        match *group {
            [a, b, c] => self.too_big_error(start, group_sum(&[a, b, c]), false),
            [c, d] => self.too_big_error(start, last_sum(&[c, d]), true),
            _ => Some(self.invalid_len_error(data.len())),
        }
    }

    /// Creates the error for the group at the `start` of the data if its `sum` is too big.
    ///
    /// The group is the `last` group of 2 chars, or else a group of 3 chars.
    fn too_big_error(&self, start: usize, sum: u32, last: bool) -> Option<Error> {
        let (name, message, max): (&str, &'static str, u32) = if last {
            ("last group", "last group is too big", u8::MAX as u32)
        } else {
            ("group", "group is too big", u16::MAX as u32)
        };
        (sum > max).then(|| {
            invalid_with(
                Some(start),
                message,
                format_args!("{name} is too big: {sum} > {max}"),
            )
        })
    }
}

impl Encoder for Base45 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base45::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base45::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base45::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base45::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base45 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base45::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base45::encode_as_string(self, data)
    }
}

impl Decoder for Base45 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Base45::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base45::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base45::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base45::decode_as_vec(self, data)
    }
}

impl Validator for Base45 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base45::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base45::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base45::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base45::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl IncrementalEncoder for Base45 {
    fn block_len(&self) -> usize {
        2
    }
}

impl IncrementalDecoder for Base45 {
    fn decodable_len(&self, data: &[u8]) -> usize {
        data.len() / 3 * 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = Base45.encoded_len_for(3);
        assert_eq!(LEN, 5);

        for len in (0..=20).chain([
            isize::MAX as usize,
            usize::MAX / 2 + 1,
            usize::MAX - 1,
            usize::MAX,
        ]) {
            let expected: u128 = len as u128 / 2 * 3 + len as u128 % 2 * 2;
            let expected: usize = expected.min(usize::MAX as u128) as usize;
            assert_eq!(Base45.encoded_len_for(len), expected, "len={len}");
        }
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
        for len in 0..=20 {
            let data: Vec<u8> = vec![0xA5; len];
            let encoded_len: usize = Base45.encoded_len(&data);
            let mut target: Vec<u8> = vec![0; encoded_len];
            assert_eq!(
                Base45
                    .encode_to_slice(&data, &mut target)
                    .expect("the target is long enough"),
                encoded_len,
                "len={len}"
            );
            assert_eq!(
                Base45.decoded_len(&target).expect("the data is valid"),
                len,
                "len={len}"
            );
        }
        let test_cases: &[&str] = &["0", "0000", "0000000"];
        for data in test_cases {
            let result: Result<usize, Error> = Base45.decoded_len(data);
            assert!(
                matches!(result, Err(Error::InvalidEncodedData(_))),
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 4] = [0xA5; 4];
        assert_eq!(
            Base45
                .encode_to_slice(b"AB", &mut target)
                .expect("the target is long enough"),
            3
        );
        assert_eq!(&target, b"BB8\xA5");

        let result: Result<usize, Error> = Base45.encode_to_slice(b"ABC", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            Base45
                .decode_to_slice("BB8", &mut target)
                .expect("the data is valid"),
            2
        );
        assert_eq!(&target, b"AB\xA5");

        let result: Result<usize, Error> = Base45.decode_to_slice("BB8BB8", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));

        let result: Result<usize, Error> = Base45.decode_to_slice("BB8B", &mut target);
        assert!(matches!(result, Err(Error::InvalidEncodedData(_))));
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("BB8", true),
            ("U5", true),
            ("BB", false),
            ("B", false),
            ("GGW", false),
            ("V5", false),
            ("bb8", false),
        ];
        for (data, expected) in test_cases {
            assert_eq!(Base45.is_valid(data), *expected, "data={data:?}");
            assert_eq!(Base45.is_canonical(data), *expected, "data={data:?}");
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        // The examples of RFC 9285.
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"AB", "BB8"),
            (b"Hello!!", "%69 VD92EX0"),
            (b"base-45", "UJCLQE7W581"),
            (b"ietf!", "QED8WEX0"),
            (b"\x00", "00"),
            (b"\xFF\xFF", "FGW"),
        ];
        crate::test::test_string_encoder(&Base45, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("BB8", b"AB"),
            ("%69 VD92EX0", b"Hello!!"),
            ("UJCLQE7W581", b"base-45"),
            ("QED8WEX0", b"ietf!"),
            ("U5", b"\xFF"),
            ("FGW", b"\xFF\xFF"),
        ];
        crate::test::test_decoder(&Base45, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        crate::test::test_round_trip(&Base45, &Base45, 200);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        // `GGW` is the invalid example of RFC 9285. The last data has an invalid length.
        let test_cases: &[(&str, bool)] = &[
            ("QED8WEX0", true),
            ("GGW", false),
            ("ZZZZZZ", false),
            ("QED8WEX", false),
        ];
        crate::test::test_validator(&Base45, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] =
            &[(b"GGW", Some(0), "group is too big: 65536 > 65535")];
        crate::test::test_non_canonical_reasons(&Base45, test_cases);

        let test_cases: &[(&[u8], bool)] = &[(b"", true), (b"BB8", true), (b"GGW", false)];
        crate::test::test_canonical(&Base45, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"QED8WEx0", Some(6), "invalid char 'x'"),
            (
                b"QED8WEX",
                None,
                "invalid number of chars: 7 (can't be 1 more than a multiple of 3)",
            ),
            (b"QED8WEXx", Some(7), "invalid char 'x'"),
            (b"QED8WEX0x", Some(8), "invalid char 'x'"),
            (b"GGW", Some(0), "group is too big: 65536 > 65535"),
            (b"GGWa", Some(0), "group is too big: 65536 > 65535"),
            (b"QEDZZZZZZ", Some(3), "group is too big: 72485 > 65535"),
            (b"QEDZZ", Some(3), "last group is too big: 1610 > 255"),
        ];
        crate::test::test_invalid_reasons(&Base45, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn codes_data_in_parts() {
        crate::test::test_incremental(&Base45, 20);
        let test_cases: &[&str] = &["", "B", "BB8", "%69 VD92EX0", "GGW"];
        crate::test::test_incremental_decoder(&Base45, test_cases);
    }
}
