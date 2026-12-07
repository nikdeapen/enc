use crate::Error::{InsufficientTargetSpace, IntegerOverflow};
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::data::percent::decode::{decode, escape_count};
use crate::data::percent::encode::{encode, encoded_count};
use crate::data::percent::validate::{is_canonical, is_valid};
use crate::data::util::as_uninit;
use crate::hex::Hex;
use crate::percent::SpecialSet;
use crate::{Decoder, Encoder, Error, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};

/// Responsible for encoding, decoding & validating percent encoded data, like the parts of a URL.
///
/// # Config
/// The letters, the digits & the chars of the special set are not encoded. Every other byte is encoded as `%XX`.
///
/// The hex config sets the case of the encoded bytes.
///
/// # Case
/// The case only applies to encoding & `is_canonical`. Decoding & `is_valid` accept either case.
///
/// # Validation
/// Decoding decodes every `%XX` whatever the config, & a `%` without 2 hex chars after it decodes as itself.
///
/// Check untrusted data with `is_valid` first.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Percent {
    hex: Hex,
    encoding_not_needed: SpecialSet,
    pass_bits: [u8; 16],
}

impl Percent {
    //! Constants

    /// The config that encodes all but the unreserved chars of RFC 3986, with uppercase hex. (the default)
    ///
    /// The encoded data is valid in any part of a URL.
    pub const UNRESERVED: Self = Self::new(Hex::UPPER, SpecialSet::from_chars(b"-._~"));
}

impl Percent {
    //! Construction

    /// Creates a percent config.
    ///
    /// The letters, the digits & the chars of the `encoding_not_needed` set are not encoded.
    ///
    /// The `hex` config sets the case of the encoded bytes.
    pub const fn new(hex: Hex, encoding_not_needed: SpecialSet) -> Self {
        let mut pass_bits: [u8; 16] = ALPHANUMERIC_BITS;
        encoding_not_needed.add_nibble_bits(&mut pass_bits);
        Self {
            hex,
            encoding_not_needed,
            pass_bits,
        }
    }
}

impl Default for Percent {
    fn default() -> Self {
        Self::UNRESERVED
    }
}

/// The bit of the high nibble of each letter & digit, by low nibble.
const ALPHANUMERIC_BITS: [u8; 16] = alphanumeric_bits();

/// Creates the `ALPHANUMERIC_BITS`.
const fn alphanumeric_bits() -> [u8; 16] {
    let mut bits: [u8; 16] = [0; 16];
    let mut c: u8 = 0;
    while c < 0x80 {
        if c.is_ascii_alphanumeric() {
            bits[(c & 0x0F) as usize] |= 1 << (c >> 4);
        }
        c += 1;
    }
    bits
}

impl Percent {
    //! Properties

    /// Gets the hex config.
    pub const fn hex(&self) -> Hex {
        self.hex
    }

    /// Gets the special chars that are not encoded.
    pub const fn encoding_not_needed(&self) -> SpecialSet {
        self.encoding_not_needed
    }

    /// Checks if `c` needs encoding.
    #[inline(always)]
    pub const fn needs_encoding(&self, c: u8) -> bool {
        // The high nibbles of non-ASCII bytes shift the bit out of the byte, so they always need encoding.
        let high_bit: u8 = (1u16 << (c >> 4)) as u8;
        self.pass_bits()[(c & 0x0F) as usize] & high_bit == 0
    }

    /// Gets the bit of the high nibble of each char that is not encoded, by low nibble.
    ///
    /// # Note
    /// - A char is not encoded if its low nibble's bits have the bit `1 << high nibble`.
    #[inline(always)]
    pub(crate) const fn pass_bits(&self) -> &[u8; 16] {
        &self.pass_bits
    }
}

impl Percent {
    //! Encoding

    /// Gets the length of the encoded `data`.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        self.checked_encoded_len(data.as_ref())
            .unwrap_or(usize::MAX)
    }

    /// Gets the length of the encoded `data`, or `None` if it overflows.
    fn checked_encoded_len(&self, data: &[u8]) -> Option<usize> {
        encoded_count(self, data)
            .checked_mul(2)?
            .checked_add(data.len())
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
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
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
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let mut vec: Vec<u8> = Vec::default();
        self.encode_to_vec(data, &mut vec);
        vec
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any string that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The encoded data is ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any string that grows that far.
    #[cfg(feature = "alloc")]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The encoded data is ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Percent {
    //! Decoding

    /// Gets the length of the decoded `data`.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        let data: &[u8] = data.as_ref();
        data.len() - escape_count(data) * 2
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        // A `target` as long as the `data` holds the decoded data, so the decoded length is only counted for a shorter one.
        let len: usize = if target.len() >= data.len() {
            data.len()
        } else {
            self.decoded_len(data)
        };
        let Some(target): Option<&mut [u8]> = target.get_mut(..len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        Ok(decode(data, unsafe { as_uninit(target) }))
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let data: &[u8] = data.as_ref();
        // The decoded data is at most as long as the `data`, so this skips counting the decoded length.
        target.reserve(data.len());
        let decoded_len: usize = decode(data, &mut target.spare_capacity_mut()[..data.len()]);
        // SAFETY: The decoding wrote the first `decoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        decoded_len
    }

    /// Decodes the `data` as a vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let mut vec: Vec<u8> = Vec::default();
        self.decode_to_vec(data, &mut vec);
        vec
    }
}

impl Percent {
    //! Validation

    /// Checks if the `data` is valid: chars that are not encoded & `%XX` hex in either case.
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid(self, data.as_ref())
    }

    /// Checks if the `data` is canonical: valid, with hex in the case of this config & only the bytes that need encoding encoded.
    ///
    /// Canonical data is exactly what the encoding produces, so it round-trips byte for byte.
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        is_canonical(self, data.as_ref())
    }
}

impl Encoder for Percent {
    fn encoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        self.checked_encoded_len(data).ok_or(IntegerOverflow)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Percent::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Encoder::encoded_len(self, data)?;
        Ok(Percent::encode_to_vec(self, data, target))
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Encoder::encoded_len(self, data)?;
        Ok(Percent::encode_as_vec(self, data))
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Percent {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> Result<usize, Error> {
        Encoder::encoded_len(self, data)?;
        Ok(Percent::encode_to_string(self, data, target))
    }

    fn encode_as_string(&self, data: &[u8]) -> Result<String, Error> {
        Encoder::encoded_len(self, data)?;
        Ok(Percent::encode_as_string(self, data))
    }
}

impl Decoder for Percent {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Ok(Percent::decoded_len(self, data))
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Percent::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Ok(Percent::decode_to_vec(self, data, target))
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(Percent::decode_as_vec(self, data))
    }
}

impl Validator for Percent {
    fn is_valid(&self, data: &[u8]) -> bool {
        Percent::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Percent::is_canonical(self, data)
    }
}

impl Debug for Percent {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Percent")
            .field("hex", &self.hex)
            .field(
                "encoding_not_needed",
                &format_args!("{}", self.encoding_not_needed),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::hex::Hex;
    use crate::percent::{Percent, SpecialSet};

    #[test]
    fn constants() {
        assert_eq!(Percent::default(), Percent::UNRESERVED);
        assert_eq!(Percent::UNRESERVED.hex(), Hex::UPPER);
        assert_eq!(
            Percent::UNRESERVED.encoding_not_needed(),
            SpecialSet::from_chars(b"-._~")
        );
        assert_eq!(
            format!("{:?}", Percent::UNRESERVED),
            "Percent { hex: Hex { upper: true }, encoding_not_needed: -._~ }"
        );
    }

    #[test]
    fn needs_encoding() {
        let set: SpecialSet = SpecialSet::from_chars(b" +/");
        let percent: Percent = Percent::new(Hex::LOWER, set);
        for c in 0u8..=255 {
            let expected: bool = !c.is_ascii_alphanumeric() && !set.contains(c);
            assert_eq!(percent.needs_encoding(c), expected, "c={c:#04X}");

            let expected: bool = !c.is_ascii_alphanumeric() && !b"-._~".contains(&c);
            assert_eq!(
                Percent::UNRESERVED.needs_encoding(c),
                expected,
                "c={c:#04X}"
            );
        }
    }

    #[test]
    fn encoded_len_decoded_len() {
        let test_cases: &[(&str, usize, usize)] = &[
            // (data, encoded_len, decoded_len)
            ("", 0, 0),
            ("az09-._~", 8, 8),
            (" ", 3, 1),
            ("%", 3, 1),
            ("%2", 4, 2),
            ("%20", 5, 1),
            ("%%20", 8, 2),
            ("你", 9, 3),
        ];
        for (data, encoded_len, decoded_len) in test_cases {
            let percent: Percent = Percent::UNRESERVED;
            assert_eq!(percent.encoded_len(data), *encoded_len, "data={data:?}");
            assert_eq!(percent.decoded_len(data), *decoded_len, "data={data:?}");
        }
    }

    #[test]
    fn encode_to_slice() {
        let mut target: [u8; 6] = [0xA5; 6];
        let result: Result<usize, Error> = Percent::UNRESERVED.encode_to_slice("a b", &mut target);
        assert_eq!(result.unwrap(), 5);
        assert_eq!(&target, b"a%20b\xA5");

        let result: Result<usize, Error> = Percent::UNRESERVED.encode_to_slice("a  b", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decode_to_slice() {
        // A target as long as the data, a target as long as the decoded data & a shorter target.
        let mut target: [u8; 5] = [0xA5; 5];
        assert_eq!(
            Percent::UNRESERVED
                .decode_to_slice("a%20b", &mut target)
                .unwrap(),
            3
        );
        assert_eq!(&target[..3], b"a b");

        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            Percent::UNRESERVED
                .decode_to_slice("a%20b", &mut target)
                .unwrap(),
            3
        );
        assert_eq!(&target, b"a b");

        let mut target: [u8; 2] = [0xA5; 2];
        let result: Result<usize, Error> =
            Percent::UNRESERVED.decode_to_slice("a%20b", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn is_valid_is_canonical() {
        let lower: Percent = Percent::new(Hex::LOWER, SpecialSet::from_chars(b"+-."));
        let upper: Percent = Percent::new(Hex::UPPER, SpecialSet::from_chars(b"+-."));
        let test_cases: &[(&str, bool, bool, bool)] = &[
            // (data, is_valid, lower is_canonical, upper is_canonical)
            ("", true, true, true),
            ("azAZ09+-.", true, true, true),
            ("%", false, false, false),
            ("%2", false, false, false),
            ("%2x", false, false, false),
            ("%x2", false, false, false),
            ("%%20", false, false, false),
            ("%20", true, true, true),
            ("%aa", true, true, false),
            ("%AA", true, false, true),
            ("%aA", true, false, false),
            ("%e4%BD%a0", true, false, false),
            ("%E4%BD%A0", true, false, true),
            ("%41", true, false, false),
            ("%2B", true, false, false),
            ("%25", true, true, true),
            ("!", false, false, false),
            (" ", false, false, false),
            ("~", false, false, false),
            ("你好", false, false, false),
        ];
        for (data, valid, lower_canonical, upper_canonical) in test_cases {
            assert_eq!(lower.is_valid(data), *valid, "data={data:?}");
            assert_eq!(upper.is_valid(data), *valid, "data={data:?}");
            assert_eq!(lower.is_canonical(data), *lower_canonical, "data={data:?}");
            assert_eq!(upper.is_canonical(data), *upper_canonical, "data={data:?}");
        }
    }

    #[test]
    fn is_valid_every_byte() {
        // Every byte value at a few positions of a few blocks of data, alone & as the start of an escape.
        let percent: Percent = Percent::UNRESERVED;
        for b in 0u8..=255 {
            let valid: bool = !percent.needs_encoding(b);
            for len in [1, 2, 15, 16, 17, 63, 64, 65, 100] {
                for i in [0, len / 2, len - 1] {
                    let mut data: Vec<u8> = vec![b'z'; len];
                    data[i] = b;
                    assert_eq!(percent.is_valid(&data), valid, "b={b:#04X} len={len} i={i}");
                    assert_eq!(
                        percent.is_canonical(&data),
                        valid,
                        "b={b:#04X} len={len} i={i}"
                    );

                    data.splice(i..=i, *b"%20");
                    data[i + 2] = b;
                    let valid: bool = b.is_ascii_hexdigit();
                    // The `-` & `.` chars are `%2D` & `%2E`, & they don't need encoding.
                    let canonical: bool =
                        (b.is_ascii_digit() || (b'A'..=b'C').contains(&b)) || b == b'F';
                    assert_eq!(percent.is_valid(&data), valid, "b={b:#04X} len={len} i={i}");
                    assert_eq!(
                        percent.is_canonical(&data),
                        canonical,
                        "b={b:#04X} len={len} i={i}"
                    );
                }
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn every_byte_encodes_as_canonical() {
        let lower: Percent = Percent::new(Hex::LOWER, SpecialSet::from_chars(b"+-."));
        for percent in [Percent::UNRESERVED, lower] {
            for b in 0u8..=255 {
                let encoded: String = percent.encode_as_string([b]);
                assert!(
                    percent.is_canonical(&encoded),
                    "percent={percent:?} b={b:#04X}"
                );
                assert_eq!(
                    percent.decode_as_vec(&encoded),
                    [b],
                    "percent={percent:?} b={b:#04X}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encode_as_string_decode_as_vec() {
        assert_eq!(
            Percent::UNRESERVED.encode_as_string("a b/你"),
            "a%20b%2F%E4%BD%A0"
        );
        assert_eq!(Percent::UNRESERVED.encode_as_string(b"\x00\xFF"), "%00%FF");
        assert_eq!(
            Percent::UNRESERVED.decode_as_vec("a%20b%2f%E4%BD%A0"),
            "a b/你".as_bytes()
        );
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encode() {
        let test_cases: &[(&str, &str)] = &[
            ("", ""),
            ("az", "az"),
            ("AZ", "AZ"),
            ("09", "09"),
            ("\x00\x1F", "%00%1F"),
            (" ", "%20"),
            ("+-.", "+-."),
            ("!@`~", "%21%40%60%7E"),
            ("你好", "%E4%BD%A0%E5%A5%BD"),
        ];
        let percent: Percent = Percent::new(Hex::UPPER, SpecialSet::from_chars(b"+-."));
        crate::test::test_string_encoder(&percent, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decode() {
        let test_cases: &[(&str, &str)] = &[
            ("", ""),
            ("azAZ09+-. ", "azAZ09+-. "),
            ("你好", "你好"),
            ("%", "%"),
            ("%0", "%0"),
            ("%12", "\x12"),
            ("%0x", "%0x"),
            ("%x0", "%x0"),
            ("%%00", "%\x00"),
            ("%GG", "%GG"),
            ("a%GG", "a%GG"),
            ("%e4%BD%a0", "你"),
        ];
        crate::test::test_decoder(&Percent::UNRESERVED, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trip() {
        let lower: Percent = Percent::new(Hex::LOWER, SpecialSet::from_chars(b"+-."));
        crate::test::test_round_trip(&Percent::UNRESERVED, &Percent::UNRESERVED, 200);
        crate::test::test_round_trip(&lower, &lower, 200);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validate() {
        let test_cases: &[(&str, bool)] =
            &[("", true), ("a%20", true), ("a%2", false), (" ", false)];
        crate::test::test_validator(&Percent::UNRESERVED, test_cases);
    }
}
