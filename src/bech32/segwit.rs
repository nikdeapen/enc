use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::bech32::Bech32;
use crate::bech32::checksum::hrp_checksum;
use crate::bech32::decode::{VALUES, decode, decoded_len};
use crate::bech32::encode::{CHECKSUM_LEN, encode_segwit, segwit_encoded_len};
use crate::bech32::validate::{
    data_len_error, invalid_segwit_error, is_data_len, is_valid_segwit, prefix_error, short_error,
};
use crate::util::{as_uninit, first_other_case};
use crate::{Case, Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding and validating segwit addresses from BIP-173 and BIP-350.
///
/// Bitcoin addresses that start with `bc1` are an example.
///
/// # Data
/// The data is the witness version and then the witness program, as `[version, program...]`.
///
/// # Encoding
/// - The data is the human-readable part, a `1` and the char of the version.
/// - Then it has the chars of the program and 6 chars of a checksum.
/// - The checksum is bech32 for version 0 and bech32m for the other versions.
/// - Encoding doesn't check the version or the program length.
/// - A version over 31 doesn't fit in a char. It is encoded as 31 and is never valid.
///
/// # Config
/// The human-readable part and the case are configurable.
///
/// # Case
/// The case only applies to encoding and `is_canonical`.
///
/// The `is_valid` check accepts either case, but not both in the same data.
/// Decoding accepts any mix.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// It skips the human-readable part, the checksum and the rules of the version and program.
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::bech32::Segwit;
///
/// let address: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
/// let data: Vec<u8> = Segwit::BITCOIN.validated().decode_as_vec(address)?;
/// assert_eq!(data[0], 0);
/// assert_eq!(data.len(), 21);
/// assert_eq!(Segwit::BITCOIN.encode_as_string(&data), address);
///
/// assert!(!Segwit::TESTNET.is_valid(address));
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Segwit<'a> {
    hrp: &'a str,
    hrp_checksum: u32,
    case: Case,
}

impl Segwit<'static> {
    //! Constants

    /// The addresses of the Bitcoin main network, which start with `bc1`.
    pub const BITCOIN: Self = Self {
        hrp: "bc",
        hrp_checksum: hrp_checksum(b"bc"),
        case: Case::Lower,
    };

    /// The addresses of the Bitcoin test networks, which start with `tb1`.
    pub const TESTNET: Self = Self {
        hrp: "tb",
        hrp_checksum: hrp_checksum(b"tb"),
        case: Case::Lower,
    };

    /// The addresses of the Bitcoin regression test network, which start with `bcrt1`.
    pub const REGTEST: Self = Self {
        hrp: "bcrt",
        hrp_checksum: hrp_checksum(b"bcrt"),
        case: Case::Lower,
    };
}

impl<'a> Segwit<'a> {
    //! Construction

    /// Creates a segwit config with the `hrp` and the `case`.
    ///
    /// Returns `None` if the `hrp` is not 1 to 78 chars from `!` to `~`, with letters in one case.
    ///
    /// # Note
    /// - A valid segwit address is at most 90 chars, with at least 12 chars after the `hrp`.
    /// - Those are the separator, the version, a 4-char 2-byte program and a 6-char checksum.
    /// - So an `hrp` longer than 78 chars can never be valid.
    /// - The `hrp` can be in either case.
    /// - It is encoded in the `case` and checked in either case.
    #[must_use]
    pub const fn new(hrp: &'a str, case: Case) -> Option<Self> {
        if hrp.len() <= 78 && Bech32::is_hrp(hrp.as_bytes()) {
            Some(Self {
                hrp,
                hrp_checksum: hrp_checksum(hrp.as_bytes()),
                case,
            })
        } else {
            None
        }
    }

    /// Creates a copy of this config with the `case`.
    #[must_use]
    pub const fn with_case(self, case: Case) -> Self {
        Self { case, ..self }
    }
}

impl<'a> Segwit<'a> {
    //! Properties

    /// Gets the human-readable part, in the case it was created with.
    #[must_use]
    pub const fn hrp(&self) -> &'a str {
        self.hrp
    }

    /// Gets the case.
    #[must_use]
    pub const fn case(&self) -> Case {
        self.case
    }
}

impl Segwit<'_> {
    //! Encoding

    /// Gets the length of `len` bytes encoded.
    ///
    /// The bytes are the version and `len - 1` bytes of the program.
    ///
    /// Empty data has no version.
    /// It encodes only the human-readable part, the separator and a bech32m checksum.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        segwit_encoded_len(self.hrp.len(), len)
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
        let encoded_len: usize = self.encoded_len_for(data.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..encoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The encoding only writes initialized bytes.
        self.encode(data, unsafe { as_uninit(target) });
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
        let encoded_len: usize = self.encoded_len_for(data.len());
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
        let encoded_len: usize = self.encoded_len_for(data.len());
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
        self.encode(data, &mut target.spare_capacity_mut()[..encoded_len]);
        // SAFETY: The encoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
    }

    /// Encodes the `data` into the `target`.
    ///
    /// # Note
    /// - The `target` must be exactly as long as the encoded data.
    #[inline(always)]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) {
        encode_segwit(
            self.hrp.as_bytes(),
            self.hrp_checksum,
            self.case,
            data,
            target,
        );
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: `new` keeps the human-readable part from `!` to `~`.
        // The separator and chars are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: `new` keeps the human-readable part from `!` to `~`.
        // The separator and chars are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Segwit<'_> {
    //! Decoding

    /// Gets the length of the decoded `data`, which is the version and the program.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the program chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part and the separator.
    /// It must also have room for the version and the checksum.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        let (_, program): (u8, &[u8]) = self.data_chars(data.as_ref())?;
        Ok(1 + decoded_len(program.len()))
    }

    /// Gets the version char and the program chars of the `data`.
    ///
    /// They are between the separator and the checksum.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the program chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part and the separator.
    /// It must also have room for the version and the checksum.
    #[inline(always)]
    fn data_chars<'d>(&self, data: &'d [u8]) -> Result<(u8, &'d [u8]), Error> {
        let start: usize = self.hrp.len() + 1;
        match data.len().checked_sub(CHECKSUM_LEN) {
            Some(end) if end > start && is_data_len(end - start - 1) => {
                Ok((data[start], &data[start + 1..end]))
            }
            Some(end) if end > start => Err(data_len_error(end - start - 1)),
            _ => Err(short_error(start + 1 + CHECKSUM_LEN, data.len())),
        }
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the program chars don't hold whole bytes.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    ///
    /// The `data` must have room for the human-readable part and the separator.
    /// It must also have room for the version and the checksum.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let (version, program): (u8, &[u8]) = self.data_chars(data.as_ref())?;
        let decoded_len: usize = 1 + decoded_len(program.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..decoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        self.decode(version, program, unsafe { as_uninit(target) });
        Ok(decoded_len)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the program chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part and the separator.
    /// It must also have room for the version and the checksum.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let (version, program): (u8, &[u8]) = self.data_chars(data.as_ref())?;
        let decoded_len: usize = 1 + decoded_len(program.len());
        target.reserve(decoded_len);
        self.decode_to_spare(version, program, decoded_len, target);
        Ok(decoded_len)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the program chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part and the separator.
    /// It must also have room for the version and the checksum.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let (version, program): (u8, &[u8]) = self.data_chars(data.as_ref())?;
        let decoded_len: usize = 1 + decoded_len(program.len());
        let mut vec: Vec<u8> = Vec::with_capacity(decoded_len);
        self.decode_to_spare(version, program, decoded_len, &mut vec);
        Ok(vec)
    }

    /// Decodes the `version` char and the `program` chars into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the `decoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(
        &self,
        version: u8,
        program: &[u8],
        decoded_len: usize,
        target: &mut Vec<u8>,
    ) {
        self.decode(
            version,
            program,
            &mut target.spare_capacity_mut()[..decoded_len],
        );
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
    }

    /// Decodes the `version` char and the `program` chars into the `target`.
    ///
    /// # Note
    /// - The `target` must be exactly as long as the decoded data.
    #[inline(always)]
    fn decode(&self, version: u8, program: &[u8], target: &mut [MaybeUninit<u8>]) {
        if let Some((first, target)) = target.split_first_mut() {
            first.write(VALUES[version as usize] & 31);
            decode(program, target);
        }
    }
}

impl Segwit<'_> {
    //! Validation

    /// Checks if the `data` is a valid segwit address with the human-readable part of this config.
    ///
    /// # Note
    /// - The data is in either case, but not both, and at most 90 chars.
    /// - The version is at most 16.
    /// - The checksum is bech32 for version 0 and bech32m for the other versions.
    /// - The program is 2 to 40 bytes, and 20 or 32 bytes for version 0, with the unused bits 0.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid_segwit(self.hrp.as_bytes(), self.hrp_checksum, None, data.as_ref())
    }

    /// Checks if the `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// The error names the first problem it finds.
    /// It checks the human-readable part, the length, the chars, the version and the program.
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
    /// It is exactly what the encoding produces, so it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid_segwit(
            self.hrp.as_bytes(),
            self.hrp_checksum,
            Some(self.case),
            data.as_ref(),
        )
    }

    /// Checks if the `data` is canonical, like `is_canonical`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` isn't canonical.
    ///
    /// The error has the reason of `validate`.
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
    /// It names the human-readable part, the length, or else the first problem with the rest.
    /// The rest is the chars, the version and the program.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        let hrp: &[u8] = self.hrp.as_bytes();
        let min: usize = hrp.len() + 2 + CHECKSUM_LEN;
        prefix_error(hrp, min, data)
            .unwrap_or_else(|| invalid_segwit_error(hrp, self.hrp_checksum, data))
    }
}

impl Encoder for Segwit<'_> {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Segwit::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Segwit::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Segwit::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Segwit::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Segwit<'_> {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Segwit::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Segwit::encode_as_string(self, data)
    }
}

impl Decoder for Segwit<'_> {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Segwit::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Segwit::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Segwit::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Segwit::decode_as_vec(self, data)
    }
}

impl Validator for Segwit<'_> {
    fn is_valid(&self, data: &[u8]) -> bool {
        Segwit::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Segwit::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Segwit::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Segwit::validate_canonical(self, data)
    }
}

impl Segwit<'_> {
    //! Parsing

    /// Gets the human-readable part of the `data`, which is before the last `1`.
    ///
    /// Returns `None` if the `data` has no `1`.
    ///
    /// The part is not validated, so it can be in either case and it can be empty.
    #[must_use]
    pub fn hrp_of<D>(data: &D) -> Option<&[u8]>
    where
        D: AsRef<[u8]> + ?Sized,
    {
        crate::bech32::hrp_of(data)
    }
}

impl Debug for Segwit<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Segwit")
            .field("hrp", &self.hrp)
            .field("case", &self.case)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes lowercase hex chars.
    #[cfg(feature = "dev")]
    fn unhex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("the hex is valid"))
            .collect()
    }

    /// Gets the data of the hex script of a test vector.
    ///
    /// # Note
    /// - The script is a version op, a length and a program.
    #[cfg(feature = "dev")]
    fn script_data(script: &str) -> Vec<u8> {
        let script: Vec<u8> = unhex(script);
        let version: u8 = match script[0] {
            0 => 0,
            op => op - 0x50,
        };
        let mut data: Vec<u8> = vec![version];
        data.extend_from_slice(&script[2..]);
        data
    }

    #[test]
    fn creates_a_config_only_with_a_valid_hrp() {
        let hrp_78: String = "a".repeat(78);
        let hrp_79: String = "a".repeat(79);
        let hrp_83: String = "a".repeat(83);
        let test_cases: &[(&str, bool)] = &[
            ("bc", true),
            ("BC", true),
            ("", false),
            ("bC", false),
            (&hrp_78, true),
            (&hrp_79, false),
            (&hrp_83, false),
        ];
        for (hrp, valid) in test_cases {
            let segwit: Option<Segwit> = Segwit::new(hrp, Case::Upper);
            assert_eq!(segwit.is_some(), *valid, "hrp={hrp:?}");
            if let Some(segwit) = segwit {
                assert_eq!(segwit.hrp(), *hrp, "hrp={hrp:?}");
                assert_eq!(segwit.case(), Case::Upper, "hrp={hrp:?}");
            }
        }
    }

    #[test]
    fn builds_each_constant() {
        assert_eq!(Segwit::BITCOIN.hrp(), "bc");
        assert_eq!(Segwit::TESTNET.hrp(), "tb");
        assert_eq!(Segwit::REGTEST.hrp(), "bcrt");
        for segwit in [Segwit::BITCOIN, Segwit::TESTNET, Segwit::REGTEST] {
            let expected: Option<Segwit> = Segwit::new(segwit.hrp(), Case::Lower);
            assert!(expected == Some(segwit), "segwit={segwit:?}");
        }
        assert_eq!(Segwit::BITCOIN.with_case(Case::Upper).case(), Case::Upper);
        assert_eq!(
            format!("{:?}", Segwit::BITCOIN),
            r#"Segwit { hrp: "bc", case: Lower }"#
        );
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<Segwit>(), 24);
    }

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = Segwit::BITCOIN.encoded_len_for(21);
        assert_eq!(LEN, 42);
        assert_eq!(Segwit::BITCOIN.encoded_len_for(0), 9);
        assert_eq!(Segwit::BITCOIN.encoded_len_for(1), 10);
        assert_eq!(Segwit::BITCOIN.encoded_len_for(usize::MAX), usize::MAX);
    }

    /// The valid addresses of BIP-350 and their scripts.
    #[cfg(feature = "dev")]
    const VALID: &[(&str, &str)] = &[
        (
            "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
            "0014751e76e8199196d454941c45d1b3a323f1433bd6",
        ),
        (
            "tb1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3q0sl5k7",
            "00201863143c14c5166804bd19203356da136c985678cd4d27a1b8c6329604903262",
        ),
        (
            "bc1pw508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kt5nd6y",
            "5128751e76e8199196d454941c45d1b3a323f1433bd6751e76e8199196d454941c45d1b3a323f1433bd6",
        ),
        ("BC1SW50QGDZ25J", "6002751e"),
        (
            "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs",
            "5210751e76e8199196d454941c45d1b3a323",
        ),
        (
            "tb1qqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesrxh6hy",
            "0020000000c4a5cad46221b2a187905e5266362b99d5e91c6ce24d165dab93e86433",
        ),
        (
            "tb1pqqqqp399et2xygdj5xreqhjjvcmzhxw4aywxecjdzew6hylgvsesf3hn0c",
            "5120000000c4a5cad46221b2a187905e5266362b99d5e91c6ce24d165dab93e86433",
        ),
        (
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
            "512079be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
        ),
    ];

    /// Gets the config of an address.
    #[cfg(feature = "dev")]
    fn segwit(address: &str) -> Segwit<'_> {
        let separator: usize = address.rfind('1').expect("the data has a separator");
        let case: Case = if address.bytes().any(|c: u8| c.is_ascii_uppercase()) {
            Case::Upper
        } else {
            Case::Lower
        };
        Segwit::new(&address[..separator], case).expect("the config is valid")
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_and_decodes_the_test_vectors() {
        for (address, script) in VALID {
            let segwit: Segwit = segwit(address);
            let data: Vec<u8> = script_data(script);
            crate::test::test_string_encoder(&segwit, &[(data.as_slice(), *address)]);
            crate::test::test_decoder(&segwit, &[(*address, data.as_slice())]);
            crate::test::test_validator(&segwit, &[(*address, true)]);
            crate::test::test_canonical(&segwit, &[(*address, true)]);
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 15] = [0xA5; 15];
        let result: Result<usize, Error> =
            Segwit::BITCOIN.encode_to_slice([16, 0x75, 0x1E], &mut target);
        assert!(matches!(result, Ok(14)), "result={result:?}");
        assert_eq!(&target, b"bc1sw50qgdz25j\xA5");

        let result: Result<usize, Error> =
            Segwit::BITCOIN.encode_to_slice([16, 0x75, 0x1E], &mut target[..13]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut data: [u8; 4] = [0xA5; 4];
        let result: Result<usize, Error> =
            Segwit::BITCOIN.decode_to_slice("bc1sw50qgdz25j", &mut data);
        assert!(matches!(result, Ok(3)), "result={result:?}");
        assert_eq!(data, [16, 0x75, 0x1E, 0xA5]);

        let result: Result<usize, Error> =
            Segwit::BITCOIN.decode_to_slice("bc1sw50qgdz25j", &mut data[..2]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn gets_the_decoded_len() {
        let test_cases: &[(&str, Option<usize>)] = &[
            ("bc1sw50qgdz25j", Some(3)),
            ("bc1qqqqqqq", Some(1)),
            ("bc1qqqqqq", None),
            ("bc1qqqqqqqq", None),
        ];
        for (data, expected) in test_cases {
            let result: Result<usize, Error> = Segwit::BITCOIN.decoded_len(data);
            assert_eq!(result.ok(), *expected, "data={data:?}");
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_empty_data_to_an_invalid_address() {
        // Empty data has no version and no program.
        let encoded: String = Segwit::BITCOIN.encode_as_string([]);
        assert_eq!(encoded, "bc1a8xfp7");
        assert!(!Segwit::BITCOIN.is_valid(&encoded));
    }

    /// The invalid addresses of BIP-350.
    ///
    /// # Note
    /// - Only 2 of the 10 invalid addresses of BIP-173 are here.
    const INVALID: &[&str] = &[
        "tc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq5zuyut",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqh2y7hd",
        "tb1z0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqglt7rf",
        "BC1S0XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ54WELL",
        "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",
        "tb1q0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq24jc47",
        "bc1p38j9r5y49hruaue7wxjce0updqjuyyx0kh56v8s25huc6995vvpql3jow4",
        "BC130XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ7ZWS8R",
        "bc1pw5dgrnzv",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v8n0nx0muaewav253zgeav",
        "BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
        "tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq47Zagq",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v07qwwzcrf",
        "tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vpggkg4j",
        "bc1gmk9yu",
    ];

    #[test]
    fn rejects_invalid_addresses() {
        for address in INVALID {
            for segwit in [Segwit::BITCOIN, Segwit::TESTNET] {
                assert!(
                    !segwit.is_valid(address),
                    "segwit={segwit:?} address={address:?}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn decodes_invalid_data_without_a_panic() {
        // Invalid data decodes to unspecified bytes.
        // The decoder of [Segwit::validated] rejects it.
        for address in INVALID {
            let _: Result<Vec<u8>, Error> = Segwit::BITCOIN.decode_as_vec(address);
            let result: Result<Vec<u8>, Error> = Segwit::BITCOIN.validated().decode_as_vec(address);
            assert!(result.is_err(), "address={address:?}");
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn round_trips_each_version_and_program_len() {
        for case in [Case::Upper, Case::Lower] {
            let segwit: Segwit = Segwit::BITCOIN.with_case(case);
            for version in 0..=16u8 {
                for len in 2..=40usize {
                    let mut data: Vec<u8> = vec![version];
                    data.extend((0..len).map(|i: usize| (i * 37 + usize::from(version)) as u8));
                    let valid: bool = version != 0 || len == 20 || len == 32;
                    let encoded: String = segwit.encode_as_string(&data);
                    assert_eq!(segwit.is_canonical(&encoded), valid, "encoded={encoded}");
                    let decoded: Vec<u8> =
                        segwit.decode_as_vec(&encoded).expect("the length is valid");
                    assert_eq!(decoded, data, "encoded={encoded}");
                }
            }
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&str, Option<usize>, &str)] = &[
            (
                "tc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq5zuyut",
                None,
                "the human-readable part \"tc\" is not \"bc\"",
            ),
            (
                "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqh2y7hd",
                None,
                "the checksum is for bech32, not bech32m",
            ),
            (
                "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",
                None,
                "the checksum is for bech32m, not bech32",
            ),
            (
                "bc1p38j9r5y49hruaue7wxjce0updqjuyyx0kh56v8s25huc6995vvpql3jow4",
                Some(59),
                "invalid char 'o'",
            ),
            (
                "BC130XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ7ZWS8R",
                Some(3),
                "the witness version 17 is too big (must be at most 16)",
            ),
            (
                "bc1pw5dgrnzv",
                None,
                "invalid program length: 1 bytes (must be 2 to 40)",
            ),
            (
                "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v8n0nx0muaewav253zgeav",
                None,
                "invalid program length: 41 bytes (must be 2 to 40)",
            ),
            (
                "BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
                None,
                "invalid program length: 16 bytes (must be 20 or 32 for version 0)",
            ),
            (
                "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v07qwwzcrf",
                None,
                "invalid number of data chars: 54 (can't be 1, 3 or 6 more than a multiple of 8)",
            ),
            (
                "bc1gmk9yu",
                None,
                "invalid number of chars: 9 (must be at least 10)",
            ),
        ];
        crate::test::test_invalid_reasons(&Segwit::BITCOIN.with_case(Case::Upper), test_cases);

        let test_cases: &[(&str, Option<usize>, &str)] = &[
            (
                "tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vq47Zagq",
                Some(58),
                "mixed case",
            ),
            (
                "tb1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vpggkg4j",
                Some(55),
                "the unused bits of the char are set",
            ),
        ];
        crate::test::test_invalid_reasons(&Segwit::TESTNET, test_cases);

        let long: String = format!("bc1q{}", "q".repeat(90));
        let long_invalid: String = format!("bc1b{}", "q".repeat(90));
        let test_cases: &[(&str, Option<usize>, &str)] = &[
            (
                long.as_str(),
                None,
                "invalid number of chars: 94 (must be at most 90)",
            ),
            (
                long_invalid.as_str(),
                None,
                "invalid number of chars: 94 (must be at most 90)",
            ),
        ];
        crate::test::test_invalid_reasons(&Segwit::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[(
            b"BC1SW50QGDZ25J",
            Some(0),
            "not canonical: uppercase char 'B'",
        )];
        crate::test::test_non_canonical_reasons(&Segwit::BITCOIN, test_cases);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn never_encodes_a_version_over_16_as_a_valid_address() {
        // A program of 20 bytes is valid for every version from 0 to 16.
        let mut data: [u8; 21] = [0x75; 21];
        for version in 0..=u8::MAX {
            data[0] = version;
            let address: String = Segwit::BITCOIN.encode_as_string(data);
            let is_valid: bool = Segwit::BITCOIN.is_valid(&address);
            assert_eq!(is_valid, version <= 16, "version={version} {address}");
        }
    }
}
