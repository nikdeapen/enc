use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_58::Alphabet;
use crate::data::base_58::decode::max_bytes;
use crate::data::base_58::encode::max_digits;
use crate::data::util::{all, as_uninit, decode_radix, encode_radix, invalid_char};
use crate::{Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding & validating base-58 data, like Bitcoin addresses.
///
/// # Config
/// The alphabet is configurable.
///
/// # Encoding
/// Each leading zero byte is encoded as the zero char, & the other bytes are encoded as one big number.
///
/// The big number takes time that grows with the square of its length, so base-58 is meant for short data.
///
/// # Lengths
/// The encoded & decoded lengths are only known once the data is coded, so `encoded_len` & `decoded_len` are upper bounds.
///
/// # Validation
/// Decoding does not validate the data, so invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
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
    pub const fn alphabet(&self) -> Alphabet {
        self.alphabet
    }
}

impl Base58 {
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

impl Base58 {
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
        decode_radix::<58>(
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
            decode_radix::<58>(self.alphabet.values(), self.zero_char(), data, tail).unwrap_or(0);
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

impl Base58 {
    //! Validation

    /// Checks if the `data` is valid: chars of this config.
    ///
    /// # Note
    /// - Each alphabet has the ASCII alphanumeric chars other than `0`, `I`, `O` & `l`, so the chars are checked with ranges, which vectorize.
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        all(data.as_ref(), |c| {
            (c.wrapping_sub(b'1') < 9)
                | ((c.wrapping_sub(b'A') < 26) & (c != b'I') & (c != b'O'))
                | ((c.wrapping_sub(b'a') < 26) & (c != b'l'))
        })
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
        Ok(Base58::decoded_len(self, data))
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base58::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Ok(Base58::decode_to_vec(self, data, target))
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(Base58::decode_as_vec(self, data))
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
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::base_58::{Alphabet, Base58};
    use crate::data::util::INVALID_DIGIT;

    #[test]
    fn constants() {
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
    fn encoded_len_decoded_len() {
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
                Base58::BITCOIN.decoded_len(encoded),
                *decoded_len,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encode_to_slice() {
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
    fn decode_to_slice() {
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
    fn is_valid_is_canonical() {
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
    fn is_valid_every_byte() {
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
    fn encode_as_string_decode_as_vec() {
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
                base_58.decode_as_vec(encoded),
                b"Hello, World!",
                "base_58={base_58:?}"
            );
        }
    }

    /// Decodes the lowercase `hex` chars.
    #[cfg(feature = "dev")]
    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encode() {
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
                "000111d38e5fc9071ffcd20b4a763cc9ae4f252bb4e48fd66a835e252ada93ff480d6dd43dc62a641155a5",
                "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz",
            ),
        ];
        let test_cases: Vec<(Vec<u8>, &str)> = test_cases
            .iter()
            .map(|(data, encoded)| (unhex(data), *encoded))
            .collect();
        crate::test::test_string_encoder(&Base58::BITCOIN, &test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decode() {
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
    fn round_trip() {
        for base_58 in [Base58::BITCOIN, Base58::RIPPLE, Base58::FLICKR] {
            crate::test::test_round_trip(&base_58, &base_58, 100);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validate() {
        let test_cases: &[(&str, bool)] = &[("", true), ("2g", true), ("0", false)];
        crate::test::test_validator(&Base58::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn invalid_reasons() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"2g0", "invalid char '0' at index 2"),
            (b"2gIl", "invalid char 'I' at index 2"),
        ];
        crate::test::test_invalid_reasons(&Base58::BITCOIN, test_cases);
    }
}
