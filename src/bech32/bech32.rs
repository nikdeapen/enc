use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::bech32::Variant;
use crate::bech32::checksum::hrp_checksum;
use crate::bech32::decode::{decode, decoded_len};
use crate::bech32::encode::{CHECKSUM_LEN, SEPARATOR, encode, encoded_len};
use crate::bech32::validate::{
    data_len_error, invalid_chars_error, is_data_len, is_valid, prefix_error, short_error,
};
use crate::util::{as_uninit, first_other_case};
use crate::{Case, Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding and validating bech32 and bech32m data, like Nostr keys.
///
/// The formats are from BIP-173 and BIP-350.
///
/// # Config
/// The human-readable part, the variant and the case are configurable.
///
/// # Encoding
/// The data is the human-readable part, a `1`, the chars of the bytes and 6 chars of a checksum.
///
/// The bytes are encoded like base-32 without padding.
/// The chars are `qpzry9x8gf2tvdw0s3jn54khce6mua7l`.
///
/// # Case
/// The case only applies to encoding and `is_canonical`.
///
/// The `is_valid` check accepts either case, but not both in the same data.
/// Decoding accepts any mix.
///
/// BIP-173 suggests uppercase for QR codes, and lowercase everywhere else.
///
/// # Length
/// BIP-173 limits the data to 90 chars, but Nostr and Lightning data can be longer.
/// So the length is not limited.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// It skips the human-readable part and the checksum.
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::Case;
/// use enc::bech32::{Bech32, Variant};
///
/// let bech32: Bech32 = Bech32::new("a", Variant::Bech32m, Case::Upper).unwrap();
/// let encoded: String = bech32.encode_as_string(b"Hi");
/// assert_eq!(encoded, "A1FP5SWY294Q");
/// assert_eq!(bech32.validated().decode_as_vec(&encoded)?, b"Hi");
///
/// // The human-readable part is checked, and so is the checksum.
/// let other: Bech32 = Bech32::new("b", Variant::Bech32m, Case::Upper).unwrap();
/// assert!(!other.is_valid(&encoded));
/// assert!(Bech32::new("", Variant::Bech32m, Case::Upper).is_none());
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Bech32<'a> {
    hrp: &'a str,
    hrp_checksum: u32,
    variant: Variant,
    case: Case,
}

impl<'a> Bech32<'a> {
    //! Construction

    /// Creates a bech32 config with the `hrp`, the `variant` and the `case`.
    ///
    /// Returns `None` if the `hrp` is not 1 to 83 chars from `!` to `~`, with letters in one case.
    ///
    /// # Note
    /// - The `hrp` can be in either case.
    /// - It is encoded in the `case` and checked in either case.
    #[must_use]
    pub const fn new(hrp: &'a str, variant: Variant, case: Case) -> Option<Self> {
        if Self::is_hrp(hrp.as_bytes()) {
            Some(Self {
                hrp,
                hrp_checksum: hrp_checksum(hrp.as_bytes()),
                variant,
                case,
            })
        } else {
            None
        }
    }

    /// Creates a copy of this config with the `variant`.
    #[must_use]
    pub const fn with_variant(self, variant: Variant) -> Self {
        Self { variant, ..self }
    }

    /// Creates a copy of this config with the `case`.
    #[must_use]
    pub const fn with_case(self, case: Case) -> Self {
        Self { case, ..self }
    }

    /// Checks if the `hrp` is 1 to 83 chars from `!` to `~`, with letters in one case.
    pub(crate) const fn is_hrp(hrp: &[u8]) -> bool {
        if hrp.is_empty() || hrp.len() > 83 {
            return false;
        }
        let (mut upper, mut lower): (bool, bool) = (false, false);
        let mut i: usize = 0;
        while i < hrp.len() {
            if !matches!(hrp[i], b'!'..=b'~') {
                return false;
            }
            upper |= hrp[i].is_ascii_uppercase();
            lower |= hrp[i].is_ascii_lowercase();
            i += 1;
        }
        !(upper && lower)
    }
}

impl<'a> Bech32<'a> {
    //! Properties

    /// Gets the human-readable part, in the case it was created with.
    #[must_use]
    pub const fn hrp(&self) -> &'a str {
        self.hrp
    }

    /// Gets the variant.
    #[must_use]
    pub const fn variant(&self) -> Variant {
        self.variant
    }

    /// Gets the case.
    #[must_use]
    pub const fn case(&self) -> Case {
        self.case
    }
}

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
    let data: &[u8] = data.as_ref();
    let separator: usize = data.iter().rposition(|c| *c == SEPARATOR)?;
    Some(&data[..separator])
}

impl Bech32<'_> {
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
        hrp_of(data)
    }
}

impl Bech32<'_> {
    //! Encoding

    /// Gets the length of `len` bytes encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        encoded_len(self.hrp.len(), len)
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
        let encoded_len: usize = encoded_len(self.hrp.len(), data.len());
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
        let encoded_len: usize = encoded_len(self.hrp.len(), data.len());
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
        let encoded_len: usize = encoded_len(self.hrp.len(), data.len());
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

    /// Encodes the `data` into the `target`, which is exactly as long as the encoded data.
    #[inline(always)]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) {
        encode(
            self.hrp.as_bytes(),
            self.hrp_checksum,
            self.variant,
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

impl Bech32<'_> {
    //! Decoding

    /// Gets the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the data chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        Ok(decoded_len(self.data_chars(data.as_ref())?.len()))
    }

    /// Gets the data chars of the `data`, between the separator and the checksum.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the data chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    #[inline(always)]
    fn data_chars<'d>(&self, data: &'d [u8]) -> Result<&'d [u8], Error> {
        let start: usize = self.hrp.len() + 1;
        match data.len().checked_sub(CHECKSUM_LEN) {
            Some(end) if end >= start && is_data_len(end - start) => Ok(&data[start..end]),
            Some(end) if end >= start => Err(data_len_error(end - start)),
            _ => Err(short_error(start + CHECKSUM_LEN, data.len())),
        }
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the data chars don't hold whole bytes.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        let chars: &[u8] = self.data_chars(data)?;
        let decoded_len: usize = decoded_len(chars.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..decoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        decode(chars, unsafe { as_uninit(target) });
        Ok(decoded_len)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the data chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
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
        let chars: &[u8] = self.data_chars(data)?;
        let decoded_len: usize = decoded_len(chars.len());
        target.reserve(decoded_len);
        self.decode_to_spare(chars, decoded_len, target);
        Ok(decoded_len)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InvalidEncodedData` if the data chars don't hold whole bytes.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        let chars: &[u8] = self.data_chars(data)?;
        let decoded_len: usize = decoded_len(chars.len());
        let mut vec: Vec<u8> = Vec::with_capacity(decoded_len);
        self.decode_to_spare(chars, decoded_len, &mut vec);
        Ok(vec)
    }

    /// Decodes the data `chars` into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the `decoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(&self, chars: &[u8], decoded_len: usize, target: &mut Vec<u8>) {
        decode(chars, &mut target.spare_capacity_mut()[..decoded_len]);
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
    }
}

impl Bech32<'_> {
    //! Validation

    /// Checks if the `data` is valid.
    ///
    /// Valid data has the human-readable part of this config and the separator.
    /// Then it has the chars and the checksum of the variant.
    ///
    /// # Note
    /// - The data is in either case, but not both.
    /// - The chars before the checksum are bytes.
    /// - So their count is not 1, 3 or 6 more than a multiple of 8, and the unused bits are 0.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid(
            self.hrp.as_bytes(),
            self.hrp_checksum,
            self.variant,
            None,
            data.as_ref(),
        )
    }

    /// Checks if the `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// With `alloc` enabled, the error names the first problem.
    /// The problem is with the human-readable part, the length or the chars.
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
        is_valid(
            self.hrp.as_bytes(),
            self.hrp_checksum,
            self.variant,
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
    /// It names the human-readable part, the length, or else the first problem with the chars.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        let hrp: &[u8] = self.hrp.as_bytes();
        let min: usize = hrp.len() + 1 + CHECKSUM_LEN;
        prefix_error(hrp, min, data)
            .unwrap_or_else(|| invalid_chars_error(hrp, self.hrp_checksum, self.variant, data))
    }
}

impl Encoder for Bech32<'_> {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Bech32::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Bech32::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Bech32::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Bech32::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Bech32<'_> {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Bech32::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Bech32::encode_as_string(self, data)
    }
}

impl Decoder for Bech32<'_> {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Bech32::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Bech32::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Bech32::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Bech32::decode_as_vec(self, data)
    }
}

impl Validator for Bech32<'_> {
    fn is_valid(&self, data: &[u8]) -> bool {
        Bech32::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Bech32::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Bech32::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Bech32::validate_canonical(self, data)
    }
}

impl Debug for Bech32<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Bech32")
            .field("hrp", &self.hrp)
            .field("variant", &self.variant)
            .field("case", &self.case)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use crate::bech32::{Bech32, Variant};
    use crate::{Case, Error};

    /// The bech32 config with the `a` human-readable part.
    const A: Bech32 = Bech32::new("a", Variant::Bech32, Case::Lower).unwrap();

    /// The uppercase bech32 config with the `a` human-readable part.
    const A_UPPER: Bech32 = Bech32::new("a", Variant::Bech32, Case::Upper).unwrap();

    #[test]
    fn new() {
        let hrp_83: &str = &"a".repeat(83);
        let hrp_84: &str = &"a".repeat(84);
        let test_cases: &[(&str, bool)] = &[
            ("a", true),
            ("npub", true),
            ("!~?1", true),
            (hrp_83, true),
            ("", false),
            (hrp_84, false),
            ("A", true),
            ("NPUB", true),
            ("nPub", false),
            ("a b", false),
            ("a\x7F", false),
            ("é", false),
        ];
        for (hrp, valid) in test_cases {
            let bech_32: Option<Bech32> = Bech32::new(hrp, Variant::Bech32m, Case::Upper);
            assert_eq!(bech_32.is_some(), *valid, "hrp={hrp:?}");
            if let Some(bech_32) = bech_32 {
                assert_eq!(bech_32.hrp(), *hrp, "hrp={hrp:?}");
                assert_eq!(bech_32.variant(), Variant::Bech32m, "hrp={hrp:?}");
                assert_eq!(bech_32.case(), Case::Upper, "hrp={hrp:?}");
            }
        }
        assert_eq!(
            format!("{A:?}"),
            r#"Bech32 { hrp: "a", variant: Bech32, case: Lower }"#
        );
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<Bech32>(), 24);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn uppercase_hrp() {
        // A config with an uppercase human-readable part codes data like one with a lowercase part.
        for case in [Case::Lower, Case::Upper] {
            let lower: Bech32 = Bech32::new("npub", Variant::Bech32, case).unwrap();
            let upper: Bech32 = Bech32::new("NPUB", Variant::Bech32, case).unwrap();
            let encoded: String = lower.encode_as_string(b"Hello");
            assert_eq!(upper.encode_as_string(b"Hello"), encoded, "case={case:?}");
            assert!(upper.is_canonical(&encoded), "case={case:?}");
            for data in [encoded.to_ascii_lowercase(), encoded.to_ascii_uppercase()] {
                assert!(upper.is_valid(&data), "case={case:?} data={data}");
                assert_eq!(upper.decode_as_vec(&data).unwrap(), b"Hello", "data={data}");
            }
        }
    }

    #[test]
    fn hrp_of() {
        let test_cases: &[(&[u8], Option<&[u8]>)] = &[
            (b"npub1qqqq", Some(b"npub")),
            (b"NPUB1QQQQ", Some(b"NPUB")),
            (b"11qqqq", Some(b"1")),
            (b"1qqqq", Some(b"")),
            (b"npub", None),
            (b"", None),
        ];
        for (data, expected) in test_cases {
            assert_eq!(crate::bech32::hrp_of(data), *expected, "data={data:?}");
            assert_eq!(Bech32::hrp_of(data), *expected, "data={data:?}");
            assert_eq!(
                crate::bech32::Bech32Values::hrp_of(data),
                *expected,
                "data={data:?}"
            );
            assert_eq!(
                crate::bech32::Segwit::hrp_of(data),
                *expected,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encoded_len_for() {
        const LEN: usize = A.encoded_len_for(1);
        assert_eq!(LEN, 10);

        for len in (0..=20).chain([
            isize::MAX as usize,
            usize::MAX / 2 + 1,
            usize::MAX - 1,
            usize::MAX,
        ]) {
            let expected: u128 = (len as u128 * 8).div_ceil(5) + 8;
            let expected: usize = expected.min(usize::MAX as u128) as usize;
            assert_eq!(A.encoded_len_for(len), expected, "len={len}");
        }
    }

    #[test]
    fn encoded_len_decoded_len() {
        let npub: Bech32 = Bech32::new("npub", Variant::Bech32, Case::Lower).unwrap();
        let test_cases: &[(Bech32, &[u8], usize, &str, usize)] = &[
            // (config, data, encoded_len, encoded, decoded_len)
            (A, b"", 8, "a12uel5l", 0),
            (A, b"\xFF", 10, "a1lu9cgf6y", 1),
            (
                npub,
                &[0x5A; 32],
                63,
                "npub1tfd95kj6tfd95kj6tfd95kj6tfd95kj6tfd95kj6tfd95kj6tfdq895xwl",
                32,
            ),
        ];
        for (bech_32, data, encoded_len, encoded, decoded_len) in test_cases {
            assert_eq!(bech_32.encoded_len(data), *encoded_len, "data={data:?}");
            assert!(bech_32.is_canonical(encoded), "data={data:?}");
            let result: Result<usize, Error> = bech_32.decoded_len(encoded);
            assert!(
                matches!(result, Ok(len) if len == *decoded_len),
                "data={data:?} result={result:?}"
            );
        }
        // Data that is too short, and 1, 3 or 6 data chars, which don't hold whole bytes.
        for data in [
            "",
            "a",
            "a1",
            "a1qqqq",
            "a12uel5",
            "a1qqqqqqq",
            "a1qqqqqqqqq",
            "a1qqqqqqqqqqqq",
        ] {
            let result: Result<usize, Error> = A.decoded_len(data);
            assert!(
                matches!(result, Err(Error::InvalidEncodedData(_))),
                "data={data:?} result={result:?}"
            );
        }
    }

    #[test]
    fn encode_to_slice() {
        let mut target: [u8; 11] = [0xA5; 11];
        let result: Result<usize, Error> = A.encode_to_slice(b"\xFF", &mut target);
        assert!(matches!(result, Ok(10)), "result={result:?}");
        assert_eq!(&target, b"a1lu9cgf6y\xA5");

        let result: Result<usize, Error> = A_UPPER.encode_to_slice(b"\xFF", &mut target);
        assert!(matches!(result, Ok(10)), "result={result:?}");
        assert_eq!(&target, b"A1LU9CGF6Y\xA5");

        let result: Result<usize, Error> = A.encode_to_slice(b"\xFF", &mut target[..9]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn decode_to_slice() {
        let mut target: [u8; 2] = [0xA5; 2];
        let result: Result<usize, Error> = A.decode_to_slice("a1lu9cgf6y", &mut target);
        assert!(matches!(result, Ok(1)), "result={result:?}");
        assert_eq!(&target, b"\xFF\xA5");

        let result: Result<usize, Error> = A.decode_to_slice("a1lu9cgf6y", &mut target[..0]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn is_valid_is_canonical() {
        let test_cases: &[(&str, bool, bool)] = &[
            // (data, is_valid, is_canonical)
            ("a12uel5l", true, true),
            ("A12UEL5L", true, false),
            ("a1lu9cgf6y", true, true),
            ("a12UEL5L", false, false),
            ("a1lqfn3a", false, false),
            ("b12uel5l", false, false),
            ("a12uel5m", false, false),
            ("a12uelbl", false, false),
            ("a1llttal5m", false, false),
            ("a1q3g6mn3", false, false),
            ("a1qqqd87cpp", false, false),
            ("a22uel5l", false, false),
            ("a12uel5", false, false),
            ("a1", false, false),
            ("", false, false),
        ];
        for (data, valid, canonical) in test_cases {
            assert_eq!(A.is_valid(data), *valid, "data={data:?}");
            assert_eq!(A.is_canonical(data), *canonical, "data={data:?}");
            let upper_canonical: bool = *valid && !data.bytes().any(|c| c.is_ascii_lowercase());
            assert_eq!(A_UPPER.is_canonical(data), upper_canonical, "data={data:?}");
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encode_as_string_decode_as_vec() {
        let test_cases: &[(Variant, &str)] = &[
            (Variant::Bech32, "x1fpjkcmr09ss9wmmjd3jzz8yf62x"),
            (Variant::Bech32m, "x1fpjkcmr09ss9wmmjd3jzzjcek0y"),
        ];
        for (variant, encoded) in test_cases {
            let bech_32: Bech32 = Bech32::new("x", *variant, Case::Lower).unwrap();
            assert_eq!(
                bech_32.encode_as_string(b"Hello, World!"),
                *encoded,
                "variant={variant:?}"
            );
            let decoded: Result<Vec<u8>, Error> = bech_32.decode_as_vec(encoded);
            assert!(
                matches!(&decoded, Ok(decoded) if decoded == b"Hello, World!"),
                "variant={variant:?} decoded={decoded:?}"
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
        // The test vectors of BIP-173 and BIP-350 that encode whole bytes.
        let long_data: String = "00".repeat(51);
        let long_encoded: String = format!("11{}c8247j", "q".repeat(82));
        let test_cases: &[(&str, Variant, &str, &str)] = &[
            ("a", Variant::Bech32, "", "a12uel5l"),
            ("?", Variant::Bech32, "", "?1ezyfcl"),
            (
                "abcdef",
                Variant::Bech32,
                "00443214c74254b635cf84653a56d7c675be77df",
                "abcdef1qpzry9x8gf2tvdw0s3jn54khce6mua7lmqqqxw",
            ),
            (
                "split",
                Variant::Bech32,
                "c5f38b70305f519bf66d85fb6cf03058f3dde463ecd7918f2dc743918f2d",
                "split1checkupstagehandshakeupstreamerranterredcaperred2y9e3w",
            ),
            ("a", Variant::Bech32m, "", "a1lqfn3a"),
            ("?", Variant::Bech32m, "", "?1v759aa"),
            (
                "abcdef",
                Variant::Bech32m,
                "ffbbcdeb38bdab49ca307b9ac5a928398a418820",
                "abcdef1l7aum6echk45nj3s0wdvt2fg8x9yrzpqzd3ryx",
            ),
            (
                "split",
                Variant::Bech32m,
                "c5f38b70305f519bf66d85fb6cf03058f3dde463ecd7918f2dc743918f2d",
                "split1checkupstagehandshakeupstreamerranterredcaperredlc445v",
            ),
            (
                concat!(
                    "an83characterlonghumanreadablepartthatcontains",
                    "thenumber1andtheexcludedcharactersbio",
                ),
                Variant::Bech32,
                "",
                concat!(
                    "an83characterlonghumanreadablepartthatcontains",
                    "thenumber1andtheexcludedcharactersbio1tt5tgs",
                ),
            ),
            ("1", Variant::Bech32, &long_data, &long_encoded),
            (
                concat!(
                    "an83characterlonghumanreadablepartthatcontains",
                    "thetheexcludedcharactersbioandnumber1",
                ),
                Variant::Bech32m,
                "",
                concat!(
                    "an83characterlonghumanreadablepartthatcontains",
                    "thetheexcludedcharactersbioandnumber11sg7hg6",
                ),
            ),
        ];
        for (hrp, variant, data, encoded) in test_cases {
            let bech_32: Bech32 = Bech32::new(hrp, *variant, Case::Lower).unwrap();
            crate::test::test_string_encoder(&bech_32, &[(unhex(data), *encoded)]);
            crate::test::test_validator(&bech_32, &[(*encoded, true)]);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decode() {
        let test_cases: &[(&str, &[u8])] = &[
            ("a12uel5l", b""),
            ("A12UEL5L", b""),
            ("a1lu9cgf6y", b"\xFF"),
            ("A1LU9CGF6Y", b"\xFF"),
        ];
        crate::test::test_decoder(&A, test_cases);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn decode_invalid() {
        // Invalid data decodes to unspecified bytes without a panic, and `validated` rejects it.
        let test_cases: &[&[u8]] = &[
            b"a1\xFF\xFE\x80\x00qqqqqqqq",
            b"a11111111111111",
            b"b12uel5l",
            b"a12UEL5L",
            b"a1lqfn3a",
            b"a1llttal5m",
            b"a1q3g6mn3",
            b"\xFF1qqqqqqqq",
            b"a1qqqqqq",
        ];
        for data in test_cases {
            assert!(!A.is_valid(data), "data={data:?}");
            let _: Result<Vec<u8>, Error> = A.decode_as_vec(data);
            let result: Result<Vec<u8>, Error> = A.validated().decode_as_vec(data);
            assert!(result.is_err(), "data={data:?}");
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trip() {
        for variant in [Variant::Bech32, Variant::Bech32m] {
            for case in [Case::Upper, Case::Lower] {
                let bech_32: Bech32 = Bech32::new("npub", variant, case).unwrap();
                crate::test::test_round_trip(&bech_32, &bech_32, 100);
            }
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validate() {
        let test_cases: &[(&str, bool)] = &[("a12uel5l", true), ("a1lqfn3a", false)];
        crate::test::test_validator(&A, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn non_canonical_reasons() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (
                b"a12uel5",
                None,
                "invalid number of chars: 7 (must be at least 8)",
            ),
            (b"a12uel5l", Some(0), "not canonical: lowercase char 'a'"),
        ];
        crate::test::test_non_canonical_reasons(&A_UPPER, test_cases);

        let test_cases: &[(&[u8], bool)] = &[(b"A12UEL5L", true), (b"a12uel5l", false)];
        crate::test::test_canonical(&A_UPPER, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn invalid_reasons() {
        let test_cases: &[(&str, Option<usize>, &str)] = &[
            (
                "b12uel5l",
                None,
                "the human-readable part \"b\" is not \"a\"",
            ),
            (
                "ab12uel5l",
                None,
                "the human-readable part \"ab\" is not \"a\"",
            ),
            (
                "a1q1qqqqqq",
                None,
                "the human-readable part \"a1q\" is not \"a\"",
            ),
            ("a2uel5l", None, "missing the separator '1'"),
            (
                "a1uel5l",
                None,
                "invalid number of chars: 7 (must be at least 8)",
            ),
            ("a1b2uel5l", Some(2), "invalid char 'b'"),
            (
                "a1qqqqqqq",
                None,
                "invalid number of data chars: 1 (can't be 1, 3 or 6 more than a multiple of 8)",
            ),
            ("A12uel5l", Some(3), "mixed case"),
            ("A1qbqqqqqq", Some(2), "mixed case"),
            ("a1bQqqqqqq", Some(2), "invalid char 'b'"),
            ("a1lqfn3a", None, "the checksum is for bech32m, not bech32"),
            ("a12uel5m", None, "invalid checksum"),
            ("a1qpamnt9j", Some(3), "the unused bits of the char are set"),
        ];
        crate::test::test_invalid_reasons(&A, test_cases);

        let long: String = format!("{}1qqqqqqq", "b".repeat(200));
        let test_cases: &[(&str, Option<usize>, &str)] = &[(
            long.as_str(),
            None,
            "the human-readable part of 200 chars is not \"a\"",
        )];
        crate::test::test_invalid_reasons(&A, test_cases);

        let bech_32m: Bech32 = Bech32::new("a", Variant::Bech32m, Case::Lower).unwrap();
        let test_cases: &[(&str, Option<usize>, &str)] =
            &[("a12uel5l", None, "the checksum is for bech32, not bech32m")];
        crate::test::test_invalid_reasons(&bech_32m, test_cases);
    }
}
