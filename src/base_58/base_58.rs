#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_58::Alphabet;
use crate::util::{RadixCoder, all};
use crate::{Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// Responsible for encoding, decoding and validating base-58 data, like Bitcoin addresses.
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
/// - So base-58 is meant for short data.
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
/// use enc::base_58::{Alphabet, Base58};
///
/// assert_eq!(Base58::BITCOIN.encode_as_string(b"\x00\x00\x01"), "112");
/// assert_eq!(Base58::new(Alphabet::Ripple).encode_as_string(b"\x00\x00\x01"), "rrp");
/// assert_eq!(Base58::BITCOIN.decode_as_vec("112")?, b"\x00\x00\x01");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Base58 {
    alphabet: Alphabet,
}

impl Base58 {
    //! Constants

    /// The Bitcoin config, which most formats use. (the default)
    pub const BITCOIN: Self = Self::new(Alphabet::Bitcoin);

    /// The Ripple config.
    pub const RIPPLE: Self = Self::new(Alphabet::Ripple);

    /// The Flickr config.
    pub const FLICKR: Self = Self::new(Alphabet::Flickr);
}

impl Base58 {
    //! Construction

    /// Creates a base-58 config with the `alphabet`.
    #[must_use]
    pub const fn new(alphabet: Alphabet) -> Self {
        Self { alphabet }
    }
}

impl Default for Base58 {
    fn default() -> Self {
        Self::BITCOIN
    }
}

impl Base58 {
    //! Properties

    /// Gets the alphabet.
    #[must_use]
    pub const fn alphabet(&self) -> Alphabet {
        self.alphabet
    }

    /// Gets the radix coder of the alphabet.
    #[inline(always)]
    fn coder(&self) -> RadixCoder<58> {
        RadixCoder::new(self.alphabet.chars(), self.alphabet.values())
    }
}

impl Base58 {
    //! Encoding

    /// Gets an upper bound of the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    ///
    /// # Note
    /// - The bound is about 1% over the longest encoding of data this long.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        RadixCoder::<58>::max_digits(len)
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

impl Base58 {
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

impl Base58 {
    //! Validation

    /// Checks if the `data` has only chars of this config.
    ///
    /// # Note
    /// - Each alphabet has the ASCII alphanumeric chars other than `0`, `I`, `O` and `l`.
    /// - So the chars are checked with ranges, which vectorize.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        all(data.as_ref(), |c| {
            (c.wrapping_sub(b'1') < 9)
                | ((c.wrapping_sub(b'A') < 26) & (c != b'I') & (c != b'O'))
                | ((c.wrapping_sub(b'a') < 26) & (c != b'l'))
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

impl Encoder for Base58 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base58::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base58::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base58::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base58::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base58 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base58::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base58::encode_as_string(self, data)
    }
}

impl Decoder for Base58 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Base58::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base58::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base58::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base58::decode_as_vec(self, data)
    }
}

impl Validator for Base58 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base58::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base58::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base58::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base58::validate_canonical(self, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::INVALID_DIGIT;

    #[test]
    fn builds_each_constant() {
        const LEN: usize = Base58::BITCOIN.encoded_len_for(32);
        assert_eq!(LEN, Base58::BITCOIN.encoded_len([0xFF; 32]));
        assert_eq!(Base58::BITCOIN.encoded_len_for(0), 0);
        assert_eq!(Base58::default(), Base58::BITCOIN);
        assert_eq!(Base58::BITCOIN.alphabet(), Alphabet::Bitcoin);
        assert_eq!(Base58::RIPPLE.alphabet(), Alphabet::Ripple);
        assert_eq!(Base58::FLICKR.alphabet(), Alphabet::Flickr);
        assert_eq!(
            format!("{:?}", Base58::BITCOIN),
            "Base58 { alphabet: Bitcoin }"
        );
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
        let test_cases: &[(&[u8], usize, &str, usize)] = &[
            // (data, encoded_len, encoded, decoded_len)
            (b"", 0, "", 0),
            (b"\x00", 1, "1", 1),
            (b"\x00\x00\xFF", 4, "115Q", 4),
            (b"\xFF", 2, "5Q", 2),
            (
                &[0xFF; 32],
                44,
                "JEKNVnkbo3jma5nREBBJCDoXFVeKkD56V3xKrvRmWxFG",
                33,
            ),
        ];
        for (data, encoded_len, encoded, decoded_len) in test_cases {
            assert_eq!(
                Base58::BITCOIN.encoded_len(data),
                *encoded_len,
                "data={data:?}"
            );
            assert_eq!(
                Base58::BITCOIN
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
            Base58::BITCOIN.encode_to_slice(b"\x00\xFF", &mut target);
        assert!(matches!(result, Ok(3)), "result={result:?}");
        assert_eq!(&target, b"15Q\xA5");

        let result: Result<usize, Error> =
            Base58::BITCOIN.encode_to_slice(b"\x00\xFF", &mut target[..2]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut target: [u8; 3] = [0xA5; 3];
        let result: Result<usize, Error> = Base58::BITCOIN.decode_to_slice("15Q", &mut target);
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(&target, b"\x00\xFF\xA5");

        let result: Result<usize, Error> = Base58::BITCOIN.decode_to_slice("15Q", &mut target[..1]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool)] = &[
            ("", true),
            ("1", true),
            (
                "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz",
                true,
            ),
            ("0", false),
            ("I", false),
            ("O", false),
            ("l", false),
            ("+", false),
            (" 1", false),
            ("你", false),
        ];
        for (data, valid) in test_cases {
            assert_eq!(Base58::BITCOIN.is_valid(data), *valid, "data={data:?}");
            assert_eq!(Base58::BITCOIN.is_canonical(data), *valid, "data={data:?}");
        }
    }

    #[test]
    fn checks_every_byte() {
        for base_58 in [Base58::BITCOIN, Base58::RIPPLE, Base58::FLICKR] {
            for c in 0u8..=255 {
                let valid: bool = base_58.alphabet().values()[c as usize] != INVALID_DIGIT;
                assert_eq!(
                    base_58.is_valid([c]),
                    valid,
                    "base_58={base_58:?} c={c:#04X}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        let test_cases: &[(Base58, &str)] = &[
            (Base58::BITCOIN, "72k1xXWG59fYdzSNoA"),
            (Base58::RIPPLE, "fpkrxXWGn9CYdzS4ow"),
            (Base58::FLICKR, "72K1Xwvg59ExCZrnNa"),
        ];
        for (base_58, encoded) in test_cases {
            assert_eq!(
                base_58.encode_as_string(b"Hello, World!"),
                *encoded,
                "base_58={base_58:?}"
            );
            assert_eq!(
                base_58.decode_as_vec(encoded).expect("the data is valid"),
                b"Hello, World!",
                "base_58={base_58:?}"
            );
        }
    }

    /// Decodes lowercase hex chars.
    #[cfg(feature = "dev")]
    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("the chars are hex"))
            .collect()
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        // The test vectors of Bitcoin Core.
        let test_cases: &[(&str, &str)] = &[
            ("", ""),
            ("61", "2g"),
            ("626262", "a3gV"),
            ("636363", "aPEr"),
            (
                "73696d706c792061206c6f6e6720737472696e67",
                "2cFupjhnEsSn59qHXstmK2ffpLv2",
            ),
            (
                "00eb15231dfceb60925886b67d065299925915aeb172c06647",
                "1NS17iag9jJgTHD1VXjvLCEnZuQ3rJDE9L",
            ),
            ("516b6fcd0f", "ABnLTmg"),
            ("bf4f89001e670274dd", "3SEo3LWLoPntC"),
            ("572e4794", "3EFU7m"),
            ("ecac89cad93923c02321", "EJDM8drfXA6uyA"),
            ("10c8511e", "Rt5zm"),
            ("00000000000000000000", "1111111111"),
            (
                concat!(
                    "000111d38e5fc9071ffcd20b4a763cc9ae4f252bb4e4",
                    "8fd66a835e252ada93ff480d6dd43dc62a641155a5",
                ),
                "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz",
            ),
        ];
        let test_cases: Vec<(Vec<u8>, &str)> = test_cases
            .iter()
            .map(|(data, encoded): &(&str, &str)| (unhex(data), *encoded))
            .collect();
        crate::test::test_string_encoder(&Base58::BITCOIN, &test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(&str, &[u8])] = &[
            ("", b""),
            ("1", b"\x00"),
            ("11", b"\x00\x00"),
            ("2g", b"a"),
            ("a3gV", b"bbb"),
            ("115Q", b"\x00\x00\xFF"),
            ("72k1xXWG59fYdzSNoA", b"Hello, World!"),
        ];
        crate::test::test_decoder(&Base58::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        for base_58 in [Base58::BITCOIN, Base58::RIPPLE, Base58::FLICKR] {
            crate::test::test_round_trip(&base_58, &base_58, 100);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] = &[("", true), ("2g", true), ("0", false)];
        crate::test::test_validator(&Base58::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[(b"2g0", Some(2), "invalid char '0'")];
        crate::test::test_non_canonical_reasons(&Base58::BITCOIN, test_cases);

        let test_cases: &[(&[u8], bool)] = &[(b"", true), (b"2g", true), (b"2g0", false)];
        crate::test::test_canonical(&Base58::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"2g0", Some(2), "invalid char '0'"),
            (b"2gIl", Some(2), "invalid char 'I'"),
        ];
        crate::test::test_invalid_reasons(&Base58::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_every_char_of_each_alphabet() {
        let bitcoin: &str = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
        let ripple: &str = "rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz";
        let flickr: &str = "123456789abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";

        // The digits of the data are 0 to 57 in order. So it encodes as the alphabet.
        let data: Vec<u8> = Base58::BITCOIN
            .decode_as_vec(bitcoin)
            .expect("the data is valid");
        let test_cases: [(Base58, &str); 3] = [
            (Base58::BITCOIN, bitcoin),
            (Base58::RIPPLE, ripple),
            (Base58::FLICKR, flickr),
        ];
        for (base_58, encoded) in test_cases {
            let result: String = base_58.encode_as_string(&data);
            assert_eq!(result, encoded, "base_58={base_58:?}");
        }
    }
}
