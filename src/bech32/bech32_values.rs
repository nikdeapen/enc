use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::bech32::checksum::hrp_checksum;
use crate::bech32::decode::{decode_values, decoded_len, regroup_as_bytes};
use crate::bech32::encode::{
    CHECKSUM_LEN, data_chars_len, encode_values, regroup_as_values, values_encoded_len,
};
use crate::bech32::validate::{invalid_values_error, is_valid_values, prefix_error, short_error};
use crate::bech32::{Bech32, Variant};
use crate::util::{as_uninit, first_other_case};
use crate::{Case, Decoder, Encoder, Error, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding and validating the 5-bit values of bech32 and bech32m data.
///
/// The tagged fields of Lightning invoices are an example.
///
/// # Values
/// Each byte of the data is one 5-bit value, and each value is encoded as one char.
///
/// Encoding only uses the low 5 bits of each value.
/// So a byte above 31 encodes as the value of its low 5 bits.
///
/// Unlike [Bech32], the chars don't have to hold whole bytes.
/// Regroup the values of a field as bytes with `values_to_bytes`.
///
/// # Config
/// The human-readable part, the variant and the case are configurable, like [Bech32].
///
/// # Case
/// The case only applies to encoding and `is_canonical`.
///
/// The `is_valid` check accepts either case, but not both in the same data.
/// Decoding accepts any mix.
///
/// # Length
/// BIP-173 limits the data to 90 chars, but Lightning invoices can be longer.
/// So the length is not limited.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified values without a panic.
///
/// It skips the human-readable part and the checksum.
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::Case;
/// use enc::bech32::{Bech32Values, Variant};
///
/// let values: Bech32Values = Bech32Values::new("lnbc", Variant::Bech32, Case::Lower).unwrap();
/// let encoded: String = values.encode_as_string([0, 1, 2, 31]);
/// assert_eq!(encoded, "lnbc1qpzls3und5");
/// assert_eq!(values.validated().decode_as_vec(&encoded)?, [0, 1, 2, 31]);
///
/// // The 5-bit values of a field regroup as bytes.
/// assert_eq!(Bech32Values::bytes_as_values(b"Hi"), [9, 1, 20, 16]);
/// assert_eq!(Bech32Values::values_as_bytes([9, 1, 20, 16]), b"Hi");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Bech32Values<'a> {
    hrp: &'a str,
    hrp_checksum: u32,
    variant: Variant,
    case: Case,
}

impl<'a> Bech32Values<'a> {
    //! Construction

    /// Creates a bech32 values config with the `hrp`, the `variant` and the `case`.
    ///
    /// Returns `None` if the `hrp` is not 1 to 83 chars from `!` to `~`, with letters in one case.
    ///
    /// # Note
    /// - The `hrp` can be in either case.
    /// - It is encoded in the `case` and checked in either case.
    #[must_use]
    pub const fn new(hrp: &'a str, variant: Variant, case: Case) -> Option<Self> {
        if Bech32::is_hrp(hrp.as_bytes()) {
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
}

impl<'a> Bech32Values<'a> {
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

impl Bech32Values<'_> {
    //! Encoding

    /// Gets the length of `len` values encoded.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        values_encoded_len(self.hrp.len(), len)
    }

    /// Gets the length of the encoded `values`.
    #[must_use]
    pub fn encoded_len(&self, values: impl AsRef<[u8]>) -> usize {
        self.encoded_len_for(values.as_ref().len())
    }

    /// Encodes the `values` into the `target` slice.
    ///
    /// Returns the length of the encoded `values`.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the encoded length.
    pub fn encode_to_slice(
        &self,
        values: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let values: &[u8] = values.as_ref();
        let encoded_len: usize = self.encoded_len_for(values.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..encoded_len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The encoding only writes initialized bytes.
        self.encode(values, unsafe { as_uninit(target) });
        Ok(encoded_len)
    }

    /// Appends the encoded `values` to the `target` vec.
    ///
    /// Returns the length of the encoded `values`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, values: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let values: &[u8] = values.as_ref();
        let encoded_len: usize = self.encoded_len_for(values.len());
        target.reserve(encoded_len);
        self.encode_to_spare(values, encoded_len, target);
        encoded_len
    }

    /// Encodes the `values` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, values: impl AsRef<[u8]>) -> Vec<u8> {
        let values: &[u8] = values.as_ref();
        let encoded_len: usize = self.encoded_len_for(values.len());
        let mut vec: Vec<u8> = Vec::with_capacity(encoded_len);
        self.encode_to_spare(values, encoded_len, &mut vec);
        vec
    }

    /// Encodes the `values` into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the `encoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn encode_to_spare(&self, values: &[u8], encoded_len: usize, target: &mut Vec<u8>) {
        self.encode(values, &mut target.spare_capacity_mut()[..encoded_len]);
        // SAFETY: The encoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
    }

    /// Encodes the `values` into the `target`.
    ///
    /// # Note
    /// - The `target` must be exactly as long as the encoded values.
    #[inline(always)]
    fn encode(&self, values: &[u8], target: &mut [MaybeUninit<u8>]) {
        encode_values(
            self.hrp.as_bytes(),
            self.hrp_checksum,
            self.variant,
            self.case,
            values,
            target,
        );
    }

    /// Appends the encoded `values` to the `target` string.
    ///
    /// Returns the length of the encoded `values`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, values: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: `new` keeps the human-readable part from `!` to `~`.
        // The separator and chars are ASCII, so the appended bytes are valid UTF-8.
        self.encode_to_vec(values, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `values` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, values: impl AsRef<[u8]>) -> String {
        // SAFETY: `new` keeps the human-readable part from `!` to `~`.
        // The separator and chars are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(values)) }
    }
}

impl Bech32Values<'_> {
    //! Decoding

    /// Gets the number of values of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        Ok(self.data_chars(data.as_ref())?.len())
    }

    /// Gets the data chars of the `data`, between the separator and the checksum.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    #[inline(always)]
    fn data_chars<'d>(&self, data: &'d [u8]) -> Result<&'d [u8], Error> {
        let start: usize = self.hrp.len() + 1;
        match data.len().checked_sub(CHECKSUM_LEN) {
            Some(end) if end >= start => Ok(&data[start..end]),
            _ => Err(short_error(start + CHECKSUM_LEN, data.len())),
        }
    }

    /// Decodes the `data` as values into the `target` slice.
    ///
    /// Returns the number of values.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the number of values.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let chars: &[u8] = self.data_chars(data.as_ref())?;
        let Some(target): Option<&mut [u8]> = target.get_mut(..chars.len()) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The decoding only writes initialized bytes.
        decode_values(chars, unsafe { as_uninit(target) });
        Ok(chars.len())
    }

    /// Appends the values of the decoded `data` to the `target` vec.
    ///
    /// Returns the number of values.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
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
        let chars: &[u8] = self.data_chars(data.as_ref())?;
        target.reserve(chars.len());
        self.decode_to_spare(chars, target);
        Ok(chars.len())
    }

    /// Decodes the `data` as a vec of values.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is too short.
    ///
    /// The `data` must have room for the human-readable part, the separator and the checksum.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let chars: &[u8] = self.data_chars(data.as_ref())?;
        let mut vec: Vec<u8> = Vec::with_capacity(chars.len());
        self.decode_to_spare(chars, &mut vec);
        Ok(vec)
    }

    /// Decodes the data `chars` as values into the spare capacity of the `target`.
    ///
    /// # Note
    /// - The `target` must have room for the values.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(&self, chars: &[u8], target: &mut Vec<u8>) {
        decode_values(chars, &mut target.spare_capacity_mut()[..chars.len()]);
        // SAFETY: The decoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + chars.len()) };
    }
}

impl Bech32Values<'_> {
    //! Validation

    /// Checks if the `data` is valid.
    ///
    /// Valid data has the human-readable part of this config and the separator.
    /// Then it has the chars and the checksum of the variant.
    ///
    /// # Note
    /// - The data is in either case, but not both.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid_values(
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
    /// The error names the first problem.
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
        is_valid_values(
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
    /// It names the human-readable part, the length, or else the first problem with the chars.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        let hrp: &[u8] = self.hrp.as_bytes();
        let min: usize = hrp.len() + 1 + CHECKSUM_LEN;
        prefix_error(hrp, min, data)
            .unwrap_or_else(|| invalid_values_error(hrp, self.hrp_checksum, self.variant, data))
    }
}

impl Bech32Values<'_> {
    //! Regrouping

    /// Gets the number of 5-bit values of `len` bytes, with the last value padded with zero bits.
    ///
    /// Returns `usize::MAX` if the number overflows, which no target can hold.
    #[must_use]
    pub const fn values_len_for(len: usize) -> usize {
        data_chars_len(len)
    }

    /// Gets the number of whole bytes of `len` 5-bit values, without the bits left over.
    #[must_use]
    pub const fn bytes_len_for(len: usize) -> usize {
        decoded_len(len)
    }

    /// Regroups the `bytes` as 5-bit values into the `target` slice.
    ///
    /// The last value is padded with zero bits.
    ///
    /// Returns the number of values.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the number of values.
    pub fn bytes_to_values(bytes: impl AsRef<[u8]>, target: &mut [u8]) -> Result<usize, Error> {
        let bytes: &[u8] = bytes.as_ref();
        let len: usize = Self::values_len_for(bytes.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The regrouping only writes initialized bytes.
        regroup_as_values(bytes, unsafe { as_uninit(target) });
        Ok(len)
    }

    /// Regroups the low 5 bits of the `values` as bytes into the `target` slice.
    ///
    /// Returns the number of bytes.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the number of bytes.
    ///
    /// # Note
    /// - The bits left over are dropped without a check.
    /// - This is like the padding of a field of a Lightning invoice.
    pub fn values_to_bytes(values: impl AsRef<[u8]>, target: &mut [u8]) -> Result<usize, Error> {
        let values: &[u8] = values.as_ref();
        let len: usize = Self::bytes_len_for(values.len());
        let Some(target): Option<&mut [u8]> = target.get_mut(..len) else {
            return Err(InsufficientTargetSpace);
        };
        // SAFETY: The regrouping only writes initialized bytes.
        regroup_as_bytes(values, unsafe { as_uninit(target) });
        Ok(len)
    }

    /// Regroups the `bytes` as a vec of 5-bit values, with the last value padded with zero bits.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn bytes_as_values(bytes: impl AsRef<[u8]>) -> Vec<u8> {
        let bytes: &[u8] = bytes.as_ref();
        let len: usize = Self::values_len_for(bytes.len());
        let mut vec: Vec<u8> = Vec::with_capacity(len);
        regroup_as_values(bytes, &mut vec.spare_capacity_mut()[..len]);
        // SAFETY: The regrouping wrote every byte of the reserved tail.
        unsafe { vec.set_len(len) };
        vec
    }

    /// Regroups the low 5 bits of the `values` as a vec of bytes, without the bits left over.
    ///
    /// # Note
    /// - The bits left over are dropped without a check.
    /// - This is like the padding of a field of a Lightning invoice.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn values_as_bytes(values: impl AsRef<[u8]>) -> Vec<u8> {
        let values: &[u8] = values.as_ref();
        let len: usize = Self::bytes_len_for(values.len());
        let mut vec: Vec<u8> = Vec::with_capacity(len);
        regroup_as_bytes(values, &mut vec.spare_capacity_mut()[..len]);
        // SAFETY: The regrouping wrote every byte of the reserved tail.
        unsafe { vec.set_len(len) };
        vec
    }
}

impl Encoder for Bech32Values<'_> {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Bech32Values::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Bech32Values::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Bech32Values::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Bech32Values::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Bech32Values<'_> {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Bech32Values::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Bech32Values::encode_as_string(self, data)
    }
}

impl Decoder for Bech32Values<'_> {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Bech32Values::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Bech32Values::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Bech32Values::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Bech32Values::decode_as_vec(self, data)
    }
}

impl Validator for Bech32Values<'_> {
    fn is_valid(&self, data: &[u8]) -> bool {
        Bech32Values::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Bech32Values::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Bech32Values::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Bech32Values::validate_canonical(self, data)
    }
}

impl Bech32Values<'_> {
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

impl Debug for Bech32Values<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Bech32Values")
            .field("hrp", &self.hrp)
            .field("variant", &self.variant)
            .field("case", &self.case)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bech32 values config with the `a` human-readable part.
    const A: Bech32Values =
        Bech32Values::new("a", Variant::Bech32, Case::Lower).expect("the config is valid");

    /// The uppercase bech32 values config with the `a` human-readable part.
    const A_UPPER: Bech32Values =
        Bech32Values::new("a", Variant::Bech32, Case::Upper).expect("the config is valid");

    /// Gets the values of the lowercase `chars`.
    #[cfg(feature = "dev")]
    fn values(chars: &str) -> Vec<u8> {
        chars
            .bytes()
            .map(|c: u8| {
                let i: Option<usize> = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l"
                    .iter()
                    .position(|x: &u8| *x == c);
                i.expect("the char is valid") as u8
            })
            .collect()
    }

    #[test]
    fn creates_a_config_only_with_a_valid_hrp() {
        let test_cases: &[(&str, bool)] =
            &[("a", true), ("lnbc", true), ("", false), ("nPub", false)];
        for (hrp, valid) in test_cases {
            let values: Option<Bech32Values> =
                Bech32Values::new(hrp, Variant::Bech32m, Case::Upper);
            assert_eq!(values.is_some(), *valid, "hrp={hrp:?}");
            if let Some(values) = values {
                assert_eq!(values.hrp(), *hrp, "hrp={hrp:?}");
                assert_eq!(values.variant(), Variant::Bech32m, "hrp={hrp:?}");
                assert_eq!(values.case(), Case::Upper, "hrp={hrp:?}");
            }
        }
        assert_eq!(
            format!("{A:?}"),
            r#"Bech32Values { hrp: "a", variant: Bech32, case: Lower }"#
        );
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<Bech32Values>(), 24);
    }

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = A.encoded_len_for(1);
        assert_eq!(LEN, 9);
        assert_eq!(A.encoded_len_for(usize::MAX - 1), usize::MAX);
        assert_eq!(A.encoded_len_for(usize::MAX), usize::MAX);
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 10] = [0xA5; 10];
        let result: Result<usize, Error> = A.encode_to_slice([31], &mut target);
        assert!(matches!(result, Ok(9)), "result={result:?}");
        assert_eq!(target[9], 0xA5);

        let result: Result<usize, Error> = A.encode_to_slice([31], &mut target[..8]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn decodes_to_a_slice() {
        let mut encoded: [u8; 9] = [0; 9];
        assert!(matches!(A.encode_to_slice([31], &mut encoded), Ok(9)));

        let mut values: [u8; 2] = [0xA5; 2];
        let result: Result<usize, Error> = A.decode_to_slice(encoded, &mut values);
        assert!(matches!(result, Ok(1)), "result={result:?}");
        assert_eq!(values, [31, 0xA5]);

        let result: Result<usize, Error> = A.decode_to_slice(encoded, &mut values[..0]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );

        let result: Result<usize, Error> = A.decoded_len("a1uel5l");
        assert!(
            matches!(result, Err(Error::InvalidEncodedData(_))),
            "result={result:?}"
        );
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn masks_values() {
        // A byte above 31 encodes as the value of its low 5 bits.
        assert_eq!(A.encode_as_vec([0xFF, 0x20]), A.encode_as_vec([31, 0]));
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn matches_bech32() {
        // Bytes regrouped as values encode the same as the bytes encoded by [Bech32].
        for variant in [Variant::Bech32, Variant::Bech32m] {
            for case in [Case::Lower, Case::Upper] {
                let bech_32: Bech32 =
                    Bech32::new("npub", variant, case).expect("the config is valid");
                let values: Bech32Values =
                    Bech32Values::new("npub", variant, case).expect("the config is valid");
                for len in 0..40usize {
                    let bytes: Vec<u8> = (0..len).map(|i: usize| (i * 37 + 11) as u8).collect();
                    let encoded: Vec<u8> =
                        values.encode_as_vec(Bech32Values::bytes_as_values(&bytes));
                    let expected: Vec<u8> = bech_32.encode_as_vec(&bytes);
                    assert_eq!(encoded, expected, "values={values:?} len={len}");
                    assert!(values.is_canonical(&encoded), "values={values:?} len={len}");
                    let decoded: Vec<u8> =
                        values.decode_as_vec(&encoded).expect("the data is valid");
                    let decoded: Vec<u8> = Bech32Values::values_as_bytes(decoded);
                    assert_eq!(decoded, bytes, "values={values:?} len={len}");
                }
            }
        }
    }

    #[test]
    fn gets_the_values_len_and_the_bytes_len() {
        // A Lightning payment hash has 52 values. They hold 32 bytes and 4 bits left over.
        assert_eq!(Bech32Values::bytes_len_for(52), 32);
        assert_eq!(Bech32Values::values_len_for(32), 52);
    }

    #[test]
    fn regroups_bytes_as_values() {
        let mut values: [u8; 4] = [0xA5; 4];
        let result: Result<usize, Error> = Bech32Values::bytes_to_values([0xFF, 0x80], &mut values);
        assert!(matches!(result, Ok(4)), "result={result:?}");
        assert_eq!(values, [31, 30, 0, 0]);

        let result: Result<usize, Error> =
            Bech32Values::bytes_to_values([0xFF, 0x80], &mut values[..3]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn regroups_values_as_bytes() {
        let mut bytes: [u8; 3] = [0xA5; 3];
        let result: Result<usize, Error> =
            Bech32Values::values_to_bytes([31, 30, 0, 1], &mut bytes);
        assert!(matches!(result, Ok(2)), "result={result:?}");
        assert_eq!(bytes, [0xFF, 0x80, 0xA5]);

        let result: Result<usize, Error> =
            Bech32Values::values_to_bytes([31, 30, 0, 1], &mut bytes[..1]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "result={result:?}"
        );
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool)] = &[
            // (data, is_valid, is_canonical)
            ("a12uel5l", true, true),
            ("A12UEL5L", true, false),
            ("a1lu9cgf6y", true, true),
            // 1 data char doesn't hold a whole byte. Values don't have to.
            ("a1q3g6mn3", true, true),
            ("a12UEL5L", false, false),
            ("a1lqfn3a", false, false),
            ("b12uel5l", false, false),
            ("a12uel5m", false, false),
            ("a12uelbl", false, false),
            ("a22uel5l", false, false),
            ("a12uel5", false, false),
            ("a1", false, false),
            ("", false, false),
        ];
        for (data, valid, canonical) in test_cases {
            assert_eq!(A.is_valid(data), *valid, "data={data:?}");
            assert_eq!(A.is_canonical(data), *canonical, "data={data:?}");
            let upper_canonical: bool = *valid && !data.bytes().any(|c: u8| c.is_ascii_lowercase());
            assert_eq!(A_UPPER.is_canonical(data), upper_canonical, "data={data:?}");
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_and_decodes_the_test_vectors() {
        // Some of the test vectors of BIP-173 and BIP-350, as values.
        let long_encoded: String = format!("11{}udsr8", "l".repeat(83));
        let test_cases: &[(&str, Variant, &str)] = &[
            ("a", Variant::Bech32, "a12uel5l"),
            ("?", Variant::Bech32, "?1ezyfcl"),
            (
                "abcdef",
                Variant::Bech32,
                "abcdef1qpzry9x8gf2tvdw0s3jn54khce6mua7lmqqqxw",
            ),
            (
                "split",
                Variant::Bech32,
                "split1checkupstagehandshakeupstreamerranterredcaperred2y9e3w",
            ),
            ("a", Variant::Bech32m, "a1lqfn3a"),
            (
                "abcdef",
                Variant::Bech32m,
                "abcdef1l7aum6echk45nj3s0wdvt2fg8x9yrzpqzd3ryx",
            ),
            ("1", Variant::Bech32m, &long_encoded),
            (
                "split",
                Variant::Bech32m,
                "split1checkupstagehandshakeupstreamerranterredcaperredlc445v",
            ),
            ("?", Variant::Bech32m, "?1v759aa"),
        ];
        for (hrp, variant, encoded) in test_cases {
            let bech_32: Bech32Values =
                Bech32Values::new(hrp, *variant, Case::Lower).expect("the config is valid");
            let separator: usize = encoded.rfind('1').expect("the data has a separator");
            let chars: &str = &encoded[separator + 1..encoded.len() - 6];
            crate::test::test_string_encoder(&bech_32, &[(values(chars), *encoded)]);
            crate::test::test_decoder(&bech_32, &[(*encoded, values(chars))]);
            crate::test::test_validator(&bech_32, &[(*encoded, true)]);
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn decodes_invalid_data_without_a_panic() {
        // Invalid data decodes to unspecified values.
        // The decoder of [Bech32Values::validated] rejects it.
        let test_cases: &[&[u8]] = &[
            b"a1\xFF\xFE\x80\x00qqqqqqqq",
            b"b12uel5l",
            b"a12UEL5L",
            b"a1lqfn3a",
            b"\xFF1qqqqqqqq",
            b"a1qqqqq",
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
    fn names_why_data_is_invalid() {
        let test_cases: &[(&str, Option<usize>, &str)] = &[
            (
                "b12uel5l",
                None,
                "the human-readable part \"b\" is not \"a\"",
            ),
            ("a2uel5l", None, "missing the separator '1'"),
            (
                "a1uel5l",
                None,
                "invalid number of chars: 7 (must be at least 8)",
            ),
            ("a1b2uel5l", Some(2), "invalid char 'b'"),
            ("A12uel5l", Some(3), "mixed case"),
            ("a1lqfn3a", None, "the checksum is for bech32m, not bech32"),
            ("a12uel5m", None, "invalid checksum"),
        ];
        crate::test::test_invalid_reasons(&A, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] =
            &[(b"a12uel5l", Some(0), "not canonical: lowercase char 'a'")];
        crate::test::test_non_canonical_reasons(&A_UPPER, test_cases);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn ignores_the_high_bits_of_every_value() {
        for len in 0..=40 {
            let low: Vec<u8> = (0..len).map(|i: u8| i * 3 % 32).collect();
            let high: Vec<u8> = low.iter().map(|value: &u8| value | 0xE0).collect();
            assert_eq!(A.encode_as_vec(&high), A.encode_as_vec(&low), "len={len}");
            let bytes: Vec<u8> = Bech32Values::values_as_bytes(&high);
            assert_eq!(bytes, Bech32Values::values_as_bytes(&low), "len={len}");
        }
    }
}
