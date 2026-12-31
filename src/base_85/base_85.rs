use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::IncrementalEncoder;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::base_85::Variant;
use crate::base_85::ascii85::decodable_len as ascii85_decodable_len;
use crate::base_85::decode::{compact_decoded_len, decode, decode_ascii85, max_ascii85_len};
#[cfg(feature = "alloc")]
use crate::base_85::encode::{
    ASCII85_END, ASCII85_START, encode_ascii85_blocks, encode_ascii85_end,
};
use crate::base_85::encode::{compact_encoded_len, encode, encode_ascii85};
use crate::base_85::validate::{
    invalid_ascii85_error, invalid_error, is_canonical_last_git, is_valid, is_valid_ascii85,
    non_canonical_ascii85_error, non_canonical_git_error,
};
use crate::util::{as_uninit, invalid_len};
use crate::{Decoder, Encoder, Error, IncrementalDecoder, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::Arguments;
use core::mem::MaybeUninit;

/// Responsible for encoding, decoding and validating base-85 data.
///
/// # Config
/// The variant is configurable as Z85, Ascii85 or Git.
///
/// # Blocks
/// Each block of 4 bytes is encoded as 5 chars.
///
/// A short last block is encoded as 1 more char than its bytes.
/// Z85 instead pads it with zeros.
///
/// Z85 decodes the zeros it padded with, so keep the length of unaligned data to recover it.
///
/// # Ascii85
/// Ascii85 is framed by `<~` and `~>`, and a block of 4 zero bytes is encoded as `z`.
///
/// Decoding and `is_valid` accept whitespace anywhere and data without the `<~`.
/// The `is_canonical` check does not.
///
/// Ascii85 whitespace is NUL (`0x00`), tab (`\t`), LF (`\n`) and VT (`0x0B`).
/// It is also FF (`\x0C`), CR (`\r`) and space (`' '`).
///
/// A `<~` needs its `~>` to be valid, but decoding doesn't check for it.
///
/// # Lengths
/// The Ascii85 lengths depend on the `z` chars.
/// So its `encoded_len` and `decoded_len` are upper bounds.
///
/// # Validation
/// Decoding does not validate the data.
/// So invalid data decodes to unspecified bytes without a panic.
///
/// Check untrusted data with `is_valid` or `validate` first, or decode it with `validated`.
///
/// # Examples
/// ```
/// use enc::base_85::Base85;
///
/// assert_eq!(Base85::ASCII85.encode_as_string(b"\0\0\0\0Hi"), "<~z88/~>");
/// assert_eq!(Base85::ASCII85.decode_as_vec("<~ z 88/ ~>")?, b"\0\0\0\0Hi");
/// assert_eq!(Base85::GIT.encode_as_string(b"Hi"), "NNE");
/// assert_eq!(Base85::Z85.encode_as_string(b"Hi"), "nne57");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Base85 {
    variant: Variant,
}

impl Base85 {
    //! Constants

    /// The ZeroMQ Z85 config.
    pub const Z85: Self = Self::new(Variant::Z85);

    /// The Adobe Ascii85 config.
    pub const ASCII85: Self = Self::new(Variant::Ascii85);

    /// The config with the alphabet of Git and Python's `b85encode`.
    ///
    /// It encodes a short last block like `b85encode`.
    pub const GIT: Self = Self::new(Variant::Git);
}

impl Base85 {
    //! Construction

    /// Creates a base-85 config with the `variant`.
    #[must_use]
    pub const fn new(variant: Variant) -> Self {
        Self { variant }
    }
}

impl Base85 {
    //! Properties

    /// Gets the variant.
    #[must_use]
    pub const fn variant(&self) -> Variant {
        self.variant
    }
}

impl Base85 {
    //! Encoding

    /// Gets the length of `len` bytes encoded, or an upper bound of it for Ascii85.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        match self.variant {
            Variant::Z85 => len.div_ceil(4).saturating_mul(5),
            Variant::Ascii85 => compact_encoded_len(len).saturating_add(4),
            Variant::Git => compact_encoded_len(len),
        }
    }

    /// Gets the length of the encoded `data`, or an upper bound of it for Ascii85.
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
        self.encode(data.as_ref(), target)
            .ok_or(InsufficientTargetSpace)
    }

    /// Encodes the `data` into the `target`.
    ///
    /// Returns the length of the encoded `data`, or `None` if the `target` is too short.
    #[inline(always)]
    fn encode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> Option<usize> {
        if self.variant == Variant::Ascii85 {
            return encode_ascii85(data, target);
        }
        let encoded_len: usize = self.encoded_len(data);
        encode(self.variant.chars(), data, target.get_mut(..encoded_len)?);
        Some(encoded_len)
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
        let max_len: usize = self.encoded_len(data);
        target.reserve(max_len);
        self.encode_to_spare(data, max_len, target)
    }

    /// Encodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let max_len: usize = self.encoded_len(data);
        let mut vec: Vec<u8> = Vec::with_capacity(max_len);
        self.encode_to_spare(data, max_len, &mut vec);
        vec
    }

    /// Encodes the `data` into the spare capacity of the `target`.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Note
    /// - The `target` must have room for the `max_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn encode_to_spare(&self, data: &[u8], max_len: usize, target: &mut Vec<u8>) -> usize {
        // The tail holds the upper bound of the length, so the encoding always has room.
        let encoded_len: usize = self
            .encode(data, &mut target.spare_capacity_mut()[..max_len])
            .unwrap_or(0);
        // SAFETY: The encoding wrote the first `encoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
        encoded_len
    }

    /// Encodes Ascii85 into `max_len` bytes of spare capacity of the `target` with the `encode` fn.
    ///
    /// Returns the length of the encoded data.
    ///
    /// # Note
    /// - The `encode` fn must always have room in the `max_len` bytes.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn encode_ascii85_to_spare(
        &self,
        max_len: usize,
        target: &mut Vec<u8>,
        encode: impl FnOnce(&mut [MaybeUninit<u8>]) -> Option<usize>,
    ) -> usize {
        target.reserve(max_len);
        let spare: &mut [MaybeUninit<u8>] = &mut target.spare_capacity_mut()[..max_len];
        let len: Option<usize> = encode(spare);
        debug_assert!(len.is_some());
        let len: usize = len.unwrap_or(0);
        // SAFETY: The encoding wrote the first `len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + len) };
        len
    }

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The chars of a variant and the frame are ASCII.
        // So the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The chars of a variant and the frame are ASCII, so the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }
}

impl Base85 {
    //! Decoding

    /// Gets the length of the decoded `data`, or an upper bound of it for Ascii85.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the Z85 `data` length is not a multiple of 5.
    /// - `InvalidEncodedData` if the Git `data` length is 1 more than a multiple of 5.
    ///
    /// # Note
    /// - The Ascii85 bound counts the `z` chars, so it reads the whole `data`.
    /// - The Ascii85 bound saturates to `usize::MAX` if it overflows.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        match self.variant {
            Variant::Z85 if !data.len().is_multiple_of(5) => {
                Err(self.invalid_len_error(data.len()))
            }
            Variant::Git if data.len() % 5 == 1 => Err(self.invalid_len_error(data.len())),
            Variant::Ascii85 => Ok(max_ascii85_len(data)),
            _ => Ok(compact_decoded_len(data.len())),
        }
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the Z85 `data` length is not a multiple of 5.
    /// - `InvalidEncodedData` if the Git `data` length is 1 more than a multiple of 5.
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
        self.decode(data.as_ref(), target)
    }

    /// Decodes the `data` into the `target`.
    ///
    /// Returns the length of the decoded `data`.
    #[inline(always)]
    fn decode(&self, data: &[u8], target: &mut [MaybeUninit<u8>]) -> Result<usize, Error> {
        if self.variant == Variant::Ascii85 {
            return decode_ascii85(data, target).ok_or(InsufficientTargetSpace);
        }
        let decoded_len: usize = self.decoded_len(data)?;
        let target: &mut [MaybeUninit<u8>] = target
            .get_mut(..decoded_len)
            .ok_or(InsufficientTargetSpace)?;
        decode(self.variant.values(), data, target);
        Ok(decoded_len)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the Z85 `data` length is not a multiple of 5.
    /// - `InvalidEncodedData` if the Git `data` length is 1 more than a multiple of 5.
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
        let max_len: usize = self.decoded_len(data)?;
        target.reserve(max_len);
        self.decode_to_spare(data, max_len, target)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the Z85 `data` length is not a multiple of 5.
    /// - `InvalidEncodedData` if the Git `data` length is 1 more than a multiple of 5.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        let max_len: usize = self.decoded_len(data)?;
        let mut vec: Vec<u8> = Vec::with_capacity(max_len);
        self.decode_to_spare(data, max_len, &mut vec)?;
        Ok(vec)
    }

    /// Creates the error for Z85 or Git data with the invalid `len`.
    #[cold]
    #[inline(never)]
    fn invalid_len_error(&self, len: usize) -> Error {
        let rule: Arguments = match self.variant {
            Variant::Git => format_args!("can't be 1 more than a multiple of 5"),
            _ => format_args!("must be a multiple of 5"),
        };
        invalid_len("chars", len, rule)
    }

    /// Decodes the `data` into the spare capacity of the `target`.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Note
    /// - The `target` must have room for the `max_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(
        &self,
        data: &[u8],
        max_len: usize,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        // The tail holds the upper bound of the length, so the decoding always has room.
        let decoded_len: usize = self.decode(data, &mut target.spare_capacity_mut()[..max_len])?;
        // SAFETY: The decoding wrote the first `decoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        Ok(decoded_len)
    }
}

impl Base85 {
    //! Validation

    /// Checks if the `data` is valid.
    ///
    /// Valid data is chars of the variant in groups that fit in 4 bytes.
    ///
    /// # Note
    /// - A short last group has 2 to 4 chars, and Z85 has none.
    /// - Ascii85 can have whitespace anywhere and no `<~`.
    /// - An Ascii85 `z` can only be between groups.
    /// - An Ascii85 `<~` needs its `~>`.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        match self.variant {
            Variant::Z85 => data.len().is_multiple_of(5) && is_valid(self.variant.values(), data),
            Variant::Ascii85 => is_valid_ascii85::<false>(data),
            Variant::Git => is_valid(self.variant.values(), data),
        }
    }

    /// Checks if the `data` is valid, like `is_valid`, with an error that says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// With `alloc` enabled, the error names the reason.
    /// It's the first invalid char, the length, the frame or the first group that is too big.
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
    /// Canonical data is valid, with a short last group and Ascii85 as the encoding writes them.
    ///
    /// It is exactly what the encoding produces, so it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        let data: &[u8] = data.as_ref();
        match self.variant {
            Variant::Z85 => self.is_valid(data),
            Variant::Ascii85 => is_valid_ascii85::<true>(data),
            Variant::Git => self.is_valid(data) && is_canonical_last_git(data),
        }
    }

    /// Checks if the `data` is canonical, like `is_canonical`.
    ///
    /// The error says why when it isn't.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` isn't canonical.
    ///
    /// With `alloc` enabled, the error has the reason of `validate`.
    /// Or else it names the first problem of its Ascii85 frame and body or its last group.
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

    /// Creates the error for the invalid `data`.
    ///
    /// It names the first problem of its first invalid group, or of its Ascii85 frame.
    #[cold]
    #[inline(never)]
    fn invalid_error(&self, data: &[u8]) -> Error {
        match self.variant {
            Variant::Ascii85 => invalid_ascii85_error(data),
            _ => invalid_error(self.variant.values(), data, || self.decoded_len(data).err()),
        }
    }

    /// Creates the error for the `data` that isn't canonical.
    ///
    /// It has the reason the `data` is invalid.
    /// Or else it names the first problem of its Ascii85 frame and body or its last group.
    ///
    /// # Note
    /// - Valid Z85 data is canonical, so it only has the reason it is invalid.
    #[cold]
    #[inline(never)]
    fn non_canonical_error(&self, data: &[u8]) -> Error {
        match self.variant {
            Variant::Ascii85 if self.is_valid(data) => non_canonical_ascii85_error(data),
            Variant::Git if self.is_valid(data) => non_canonical_git_error(data),
            _ => self.invalid_error(data),
        }
    }
}

impl Encoder for Base85 {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Base85::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base85::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Base85::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Base85::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Base85 {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Base85::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Base85::encode_as_string(self, data)
    }
}

impl Decoder for Base85 {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Base85::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Base85::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Base85::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Base85::decode_as_vec(self, data)
    }
}

impl Validator for Base85 {
    fn is_valid(&self, data: &[u8]) -> bool {
        Base85::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Base85::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Base85::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Base85::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl IncrementalEncoder for Base85 {
    fn block_len(&self) -> usize {
        4
    }

    fn encode_start(&self, target: &mut Vec<u8>) -> usize {
        match self.variant {
            Variant::Ascii85 => {
                target.extend_from_slice(&ASCII85_START);
                ASCII85_START.len()
            }
            Variant::Z85 | Variant::Git => 0,
        }
    }

    fn encode_blocks(&self, blocks: &[u8], target: &mut Vec<u8>) -> usize {
        assert!(
            blocks.len().is_multiple_of(4),
            "blocks length must be a multiple of 4"
        );

        if self.variant != Variant::Ascii85 {
            return self.encode_to_vec(blocks, target);
        }
        let (blocks, _): (&[[u8; 4]], &[u8]) = blocks.as_chunks::<4>();
        let max_len: usize = blocks.len().saturating_mul(5);
        self.encode_ascii85_to_spare(max_len, target, |spare| {
            encode_ascii85_blocks(blocks, spare)
        })
    }

    fn encode_end(&self, last: &[u8], target: &mut Vec<u8>) -> usize {
        assert!(last.len() < 4, "last length must be less than 4");

        if self.variant != Variant::Ascii85 {
            return self.encode_to_vec(last, target);
        }
        let max_len: usize = compact_encoded_len(last.len()) + ASCII85_END.len();
        self.encode_ascii85_to_spare(max_len, target, |spare| encode_ascii85_end(last, spare))
    }
}

impl IncrementalDecoder for Base85 {
    fn decodable_len(&self, data: &[u8]) -> usize {
        match self.variant {
            Variant::Ascii85 => ascii85_decodable_len(data),
            Variant::Z85 | Variant::Git => data.len() / 5 * 5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The configs of every variant.
    const CONFIGS: [Base85; 3] = [Base85::Z85, Base85::ASCII85, Base85::GIT];

    #[test]
    fn builds_each_constant() {
        assert_eq!(Base85::Z85.variant(), Variant::Z85);
        assert_eq!(Base85::ASCII85.variant(), Variant::Ascii85);
        assert_eq!(Base85::GIT.variant(), Variant::Git);
        assert_eq!(format!("{:?}", Base85::Z85), "Base85 { variant: Z85 }");
    }

    #[test]
    fn gets_the_encoded_len_of_a_len() {
        const LEN: usize = Base85::Z85.encoded_len_for(4);
        assert_eq!(LEN, 5);

        for len in (0..=20).chain([
            isize::MAX as usize,
            usize::MAX / 2 + 1,
            usize::MAX - 1,
            usize::MAX,
        ]) {
            for base_85 in CONFIGS {
                assert_eq!(
                    base_85.encoded_len_for(len),
                    expected_encoded_len(base_85, len),
                    "base_85={base_85:?} len={len}"
                );
            }
        }
    }

    /// Gets the length of `len` bytes encoded.
    ///
    /// # Note
    /// - It's an upper bound for Ascii85.
    /// - It's computed with `u128` math and capped at `usize::MAX`.
    fn expected_encoded_len(base_85: Base85, len: usize) -> usize {
        let expected: u128 = match base_85.variant() {
            Variant::Z85 => (len as u128).div_ceil(4) * 5,
            Variant::Ascii85 => (len as u128 * 5).div_ceil(4) + 4,
            Variant::Git => (len as u128 * 5).div_ceil(4),
        };
        expected.min(usize::MAX as u128) as usize
    }

    #[test]
    fn gets_the_encoded_len() {
        let test_cases: &[(usize, [usize; 3])] = &[
            // (len, [z85, ascii85, git])
            (0, [0, 4, 0]),
            (1, [5, 6, 2]),
            (2, [5, 7, 3]),
            (3, [5, 8, 4]),
            (4, [5, 9, 5]),
            (5, [10, 11, 7]),
            (13, [20, 21, 17]),
        ];
        for (len, expected) in test_cases {
            for (base_85, expected) in CONFIGS.iter().zip(expected) {
                let data: Vec<u8> = vec![0xFF; *len];
                assert_eq!(
                    base_85.encoded_len(&data),
                    *expected,
                    "base_85={base_85:?} len={len}"
                );
            }
        }
    }

    #[test]
    fn gets_the_decoded_len() {
        let test_cases: &[(Base85, &str, Option<usize>)] = &[
            (Base85::Z85, "", Some(0)),
            (Base85::Z85, "HelloWorld", Some(8)),
            (Base85::Z85, "Hello", Some(4)),
            (Base85::Z85, "Hell", None),
            (Base85::Z85, "HelloW", None),
            (Base85::GIT, "", Some(0)),
            (Base85::GIT, "0", None),
            (Base85::GIT, "00", Some(1)),
            (Base85::GIT, "00000", Some(4)),
            (Base85::GIT, "000000", None),
            (Base85::GIT, "00000000", Some(6)),
            (Base85::ASCII85, "<~~>", Some(0)),
            (Base85::ASCII85, "<~!!~>", Some(1)),
            (Base85::ASCII85, "<~z~>", Some(4)),
            (Base85::ASCII85, " <~zz!!!!!~>\n", Some(12)),
            (Base85::ASCII85, "<~!!!!!\n\n!!!!!~>", Some(9)),
        ];
        for (base_85, data, expected) in test_cases {
            let result: Result<usize, Error> = base_85.decoded_len(data);
            match expected {
                Some(expected) => assert!(
                    matches!(result, Ok(len) if len == *expected),
                    "base_85={base_85:?} data={data:?} result={result:?}"
                ),
                None => assert!(
                    matches!(result, Err(Error::InvalidEncodedData(_))),
                    "base_85={base_85:?} data={data:?} result={result:?}"
                ),
            }
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let test_cases: &[(Base85, &[u8], &str)] = &[
            (Base85::Z85, b"\x86\x4F\xD2", "Helj$"),
            (Base85::ASCII85, b"\x00\x00\x00\x00\x00", "<~z!!~>"),
            (Base85::GIT, b"\xFF\xFF", "|Nj"),
        ];
        for (base_85, data, expected) in test_cases {
            let mut target: [u8; 8] = [0xA5; 8];
            let result: Result<usize, Error> = base_85.encode_to_slice(data, &mut target);
            check_slice(*base_85, result, &target, expected.as_bytes());

            let result: Result<usize, Error> =
                base_85.encode_to_slice(data, &mut target[..expected.len() - 1]);
            assert!(
                matches!(result, Err(Error::InsufficientTargetSpace)),
                "base_85={base_85:?} result={result:?}"
            );
        }
    }

    /// Checks that a target starts with the expected bytes and that the result is their length.
    ///
    /// # Note
    /// - The rest of the `target` must still be `0xA5`.
    fn check_slice(base_85: Base85, result: Result<usize, Error>, target: &[u8], expected: &[u8]) {
        assert!(
            matches!(result, Ok(len) if len == expected.len()),
            "base_85={base_85:?} result={result:?}"
        );
        assert_eq!(&target[..expected.len()], expected, "base_85={base_85:?}");
        assert!(
            target[expected.len()..].iter().all(|b: &u8| *b == 0xA5),
            "base_85={base_85:?}"
        );
    }

    #[test]
    fn decodes_to_a_slice() {
        let test_cases: &[(Base85, &str, &[u8])] = &[
            (Base85::Z85, "Helj$", b"\x86\x4F\xD2\x00"),
            (Base85::ASCII85, "<~z!!~>", b"\x00\x00\x00\x00\x00"),
            (Base85::GIT, "|Nj", b"\xFF\xFF"),
        ];
        for (base_85, data, expected) in test_cases {
            let mut target: [u8; 8] = [0xA5; 8];
            let result: Result<usize, Error> = base_85.decode_to_slice(data, &mut target);
            check_slice(*base_85, result, &target, expected);

            let result: Result<usize, Error> =
                base_85.decode_to_slice(data, &mut target[..expected.len() - 1]);
            assert!(
                matches!(result, Err(Error::InsufficientTargetSpace)),
                "base_85={base_85:?} result={result:?}"
            );
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn decodes_invalid_data_without_a_panic() {
        // Invalid data decodes to unspecified bytes without a panic. It only fails on its length.
        let test_cases: &[(Base85, &str, bool)] = &[
            (Base85::Z85, "\"\"\"\"\"", true),
            (Base85::Z85, "#####", true),
            (Base85::Z85, "\"\"\"\"", false),
            (Base85::GIT, "\"\"", true),
            (Base85::GIT, "~~~~~", true),
            (Base85::GIT, "\"", false),
            (Base85::ASCII85, "<~vwxyz{|}~\x01\x7F\u{FF}~>", true),
            (Base85::ASCII85, "<~!", true),
            (Base85::ASCII85, "~>~>", true),
        ];
        for (base_85, data, ok) in test_cases {
            check_decode_invalid(*base_85, data, *ok);
        }
    }

    /// Checks how invalid data decodes.
    ///
    /// # Note
    /// - The `data` must decode if `ok` and fail if not.
    /// - Its validated decoding must always fail.
    #[cfg(feature = "alloc")]
    fn check_decode_invalid(base_85: Base85, data: &str, ok: bool) {
        let mut target: Vec<u8> = vec![0; base_85.decoded_len(data).unwrap_or(0)];
        assert_eq!(
            base_85.decode_to_slice(data, &mut target).is_ok(),
            ok,
            "base_85={base_85:?} data={data:?}"
        );
        assert_eq!(
            base_85.decode_as_vec(data).is_ok(),
            ok,
            "base_85={base_85:?} data={data:?}"
        );
        assert!(
            base_85.validated().decode_as_vec(data).is_err(),
            "base_85={base_85:?} data={data:?}"
        );
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let test_cases: &[(Base85, &str, bool, bool)] = &[
            // (base_85, data, valid, canonical)
            (Base85::Z85, "", true, true),
            (Base85::Z85, "HelloWorld", true, true),
            (Base85::Z85, "Hello Worl", false, false),
            (Base85::Z85, "HelloWor", false, false),
            (Base85::Z85, "%nSc1", false, false),
            (Base85::ASCII85, "<~87cURD_*#4DfTZ)+T~>", true, true),
            (Base85::ASCII85, "87cURD_*#4DfTZ)+T~>", true, false),
            (Base85::ASCII85, "<~87cURD_*#4 DfTZ)+T~>", true, false),
            (Base85::ASCII85, "<~!!!!!~>", true, false),
            (Base85::ASCII85, "<~87cURD_*#4DfTZ)+T", false, false),
            (Base85::GIT, "NM&qnZ!92JZ*pv8Ap", true, true),
            (Base85::GIT, "NM&qnZ!92JZ*pv8Aq", true, false),
            (Base85::GIT, "NM&qnZ!92JZ*pv8A", false, false),
        ];
        for (base_85, data, valid, canonical) in test_cases {
            assert_eq!(
                base_85.is_valid(data),
                *valid,
                "base_85={base_85:?} data={data:?}"
            );
            assert_eq!(
                base_85.is_canonical(data),
                *canonical,
                "base_85={base_85:?} data={data:?}"
            );
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        let test_cases: &[(Base85, &str)] = &[
            (Base85::Z85, "nm=QNz.92jz/PV8aPIGx"),
            (Base85::ASCII85, "<~87cURD_*#4DfTZ)+T~>"),
            (Base85::GIT, "NM&qnZ!92JZ*pv8Ap"),
        ];
        for (base_85, encoded) in test_cases {
            assert_eq!(
                base_85.encode_as_string(b"Hello, World!"),
                *encoded,
                "base_85={base_85:?}"
            );
            let decoded: Vec<u8> = base_85.decode_as_vec(encoded).expect("the data is valid");
            assert_eq!(&decoded[..13], b"Hello, World!", "base_85={base_85:?}");
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn appends_to_the_target() {
        let mut encoded: String = "prefix".into();
        assert_eq!(Base85::ASCII85.encode_to_string([0; 4], &mut encoded), 5);
        assert_eq!(encoded, "prefix<~z~>");

        let mut decoded: Vec<u8> = b"prefix".to_vec();
        assert!(Base85::Z85.decode_to_vec("00000#", &mut decoded).is_err());
        assert_eq!(
            Base85::ASCII85
                .decode_to_vec("<~z!!~>", &mut decoded)
                .expect("the data is valid"),
            5
        );
        assert_eq!(&decoded, b"prefix\0\0\0\0\0");
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
        // The vectors of the Z85 spec, Adobe's Ascii85 and Python's `b85encode`.
        let test_cases: &[(Base85, &[u8], &str)] = &[
            (Base85::Z85, b"", ""),
            (
                Base85::Z85,
                b"\x86\x4F\xD2\x6F\xB5\x59\xF7\x5B",
                "HelloWorld",
            ),
            (Base85::Z85, b"\xFF\xFF\xFF\xFF", "%nSc0"),
            (Base85::ASCII85, b"", "<~~>"),
            (Base85::ASCII85, &[0; 7], "<~z!!!!~>"),
            (Base85::ASCII85, &[0xFF; 7], "<~s8W-!s8W*~>"),
            (
                Base85::ASCII85,
                b"Man is distinguished",
                "<~9jqo^BlbD-BleB1DJ+*+F(f,q~>",
            ),
            (Base85::GIT, b"", ""),
            (Base85::GIT, &[0; 5], "0000000"),
            (Base85::GIT, &[0xFF; 7], "|NsC0|Ns9"),
        ];
        for (base_85, data, encoded) in test_cases {
            crate::test::test_string_encoder(base_85, &[(*data, *encoded)]);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
        let test_cases: &[(Base85, &str, &[u8])] = &[
            (
                Base85::Z85,
                "HelloWorld",
                b"\x86\x4F\xD2\x6F\xB5\x59\xF7\x5B",
            ),
            (Base85::Z85, "Helj$", b"\x86\x4F\xD2\x00"),
            (
                Base85::ASCII85,
                "<~9jqo^BlbD-BleB1DJ+*+F(f,q~>",
                b"Man is distinguished",
            ),
            (
                Base85::ASCII85,
                "9jqo^BlbD-BleB1DJ+*+F(f,q",
                b"Man is distinguished",
            ),
            (
                Base85::ASCII85,
                "<~9jqo^\nBlbD-\nBleB1\nDJ+*+\nF(f,q~>",
                b"Man is distinguished",
            ),
            (Base85::ASCII85, "\t<~z !!~>\r\n", &[0; 5]),
            (Base85::GIT, "|NsC0|Ns9", &[0xFF; 7]),
        ];
        for (base_85, encoded, data) in test_cases {
            crate::test::test_decoder(base_85, &[(*encoded, *data)]);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        for base_85 in [Base85::ASCII85, Base85::GIT] {
            crate::test::test_round_trip(&base_85, &base_85, 100);
        }
        // Z85 pads unaligned lengths. So only multiples of 4 round-trip.
        for len in (0..=100).step_by(4) {
            let data: Vec<u8> = (0..len).map(|i: i32| (i * 37) as u8).collect();
            let encoded: String = Base85::Z85.encode_as_string(&data);
            assert!(Base85::Z85.is_canonical(&encoded), "len={len}");
            assert_eq!(
                Base85::Z85
                    .decode_as_vec(&encoded)
                    .expect("the data is valid"),
                data,
                "len={len}"
            );
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    #[should_panic(expected = "last length must be less than 4")]
    fn rejects_a_full_block_at_the_end_of_ascii85() {
        let mut target: Vec<u8> = Vec::default();
        Base85::ASCII85.encode_end(b"abcd", &mut target);
    }

    #[test]
    #[cfg(feature = "alloc")]
    #[should_panic(expected = "blocks length must be a multiple of 4")]
    fn rejects_unaligned_ascii85_blocks() {
        let mut target: Vec<u8> = Vec::default();
        Base85::ASCII85.encode_blocks(b"abc", &mut target);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        for base_85 in CONFIGS {
            let test_cases: &[(&str, bool)] = &[("~~~~~", false), ("\u{FF}", false)];
            crate::test::test_validator(&base_85, test_cases);
        }
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (
                b"<~87cURD]i,\"Ebo80",
                Some(0),
                "the \"<~\" has no \"~>\" at the end",
            ),
            (
                b"87cURD]i,\"Ebo80",
                None,
                "not canonical: the data does not start with \"<~\"",
            ),
            (
                b"  z",
                None,
                "not canonical: the data does not start with \"<~\"",
            ),
            (
                b" <~87cURD]i,\"Ebo80~>",
                Some(0),
                "not canonical: char ' ' is outside the frame",
            ),
            (
                b"<~87cURD]i,\"Ebo80~>\n",
                Some(19),
                "not canonical: byte 0x0A is outside the frame",
            ),
            (
                b"<~87cUR D]i,\"Ebo80~>",
                Some(7),
                "not canonical: char ' ' is whitespace",
            ),
            (
                b"<~z!!!!!~>",
                Some(3),
                "not canonical: group is 4 zero bytes, which encode as 'z'",
            ),
            (
                b"<~!\"~>",
                Some(2),
                "not canonical: last group is not the encoding of its bytes",
            ),
        ];
        crate::test::test_non_canonical_reasons(&Base85::ASCII85, test_cases);

        let test_cases: &[(&[u8], bool)] = &[
            (b"<~~>", true),
            (b"<~87cURD]i,\"Ebo80~>", true),
            (b"<~z!!~>", true),
            (b"", false),
            (b"<~!\"~>", false),
        ];
        crate::test::test_canonical(&Base85::ASCII85, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let max: u32 = u32::MAX;
        let test_cases: &[(&[u8], Option<usize>, String)] = &[
            (b"HelloWorl~", Some(9), "invalid char '~'".into()),
            (
                b"HelloWorl",
                None,
                "invalid number of chars: 9 (must be a multiple of 5)".into(),
            ),
            (b"HelloWor~", Some(8), "invalid char '~'".into()),
            (
                b"Hello%%%%%",
                Some(5),
                format!("group is too big: 4331409002 > {max}"),
            ),
        ];
        crate::test::test_invalid_reasons(&Base85::Z85, test_cases);

        let test_cases: &[(&[u8], Option<usize>, String)] = &[
            (b"abc\"d", Some(3), "invalid char '\"'".into()),
            (
                b"abcde1",
                None,
                "invalid number of chars: 6 (can't be 1 more than a multiple of 5)".into(),
            ),
            (
                b"|NsC0~~~~~",
                Some(5),
                format!("group is too big: 4437053124 > {max}"),
            ),
            (
                b"~~~~~\0",
                Some(0),
                format!("group is too big: 4437053124 > {max}"),
            ),
            (
                b"|NsC0~~",
                Some(5),
                "last group is too big for 1 byte".into(),
            ),
            (
                b"|NsC0~~~~",
                Some(5),
                "last group is too big for 3 bytes".into(),
            ),
        ];
        crate::test::test_invalid_reasons(&Base85::GIT, test_cases);

        let test_cases: &[(&[u8], Option<usize>, String)] = &[
            (
                b"<~87cUR",
                Some(0),
                "the \"<~\" has no \"~>\" at the end".into(),
            ),
            (b"<~87c{R", Some(5), "invalid char '{'".into()),
            (
                b"  <~87cUR~> x",
                Some(12),
                "the char 'x' is after the \"~>\" at index 9".into(),
            ),
            (
                b"<~z~>\x01",
                Some(5),
                "the byte 0x01 is after the \"~>\" at index 3".into(),
            ),
            (
                b"<~z~>~>",
                Some(5),
                "the char '~' is after the \"~>\" at index 3".into(),
            ),
            (
                b"<~z~> x~>",
                Some(6),
                "the char 'x' is after the \"~>\" at index 3".into(),
            ),
            (b"<~87c v~~>", Some(6), "invalid char 'v'".into()),
            (b"87cUzR", Some(4), "the 'z' is inside a group".into()),
            (
                b"z87cUR \n s8W-\"",
                Some(9),
                format!("group is too big: 4294967296 > {max}"),
            ),
            (
                b"<~87cURD]i,\"Ebo80s8~>",
                Some(17),
                "last group is too big for 1 byte".into(),
            ),
            (b"87cUR D", Some(6), "last group has only 1 char".into()),
        ];
        crate::test::test_invalid_reasons(&Base85::ASCII85, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn codes_data_in_parts() {
        for base_85 in [Base85::Z85, Base85::ASCII85, Base85::GIT] {
            crate::test::test_incremental(&base_85, 20);
        }
        let inputs: &[&str] = &[
            "",
            "<",
            "<~",
            "<~~>",
            "  <~ 87cUR D]i,\"Eb o80 ~>  ",
            "<~zz87cURz~>",
            "<~ z\nz \n~>",
            "87cURD]i,\"Ebo80",
            "<~87cU~>",
            "<~87cURD]i,\"Ebo80~>xyz",
        ];
        crate::test::test_incremental_decoder(&Base85::ASCII85, inputs);
        let inputs: &[&str] = &["", "HelloWorld", "Hello", "Hel", "nm=QNzY&b1A+]nf"];
        crate::test::test_incremental_decoder(&Base85::Z85, inputs);
        crate::test::test_incremental_decoder(&Base85::GIT, inputs);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_ascii85_zero_blocks_in_parts() {
        // Data with zero blocks. Ascii85 encodes them as `z`.
        let data: Vec<u8> = (0..64u8)
            .map(|i: u8| if i % 12 < 8 { 0 } else { i })
            .collect();
        for len in 0..data.len() {
            let encoded: Vec<u8> = Base85::ASCII85.encode_as_vec(&data[..len]);
            crate::test::test_incremental_decoder(&Base85::ASCII85, &[encoded]);
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_every_char_of_each_variant() {
        let z85: &str =
            "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?&<>()[]{}@%$#";
        let git: &str =
            "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";
        let ascii85: String = format!("<~{}~>", ('!'..='u').collect::<String>());

        // Each block has the next 5 digits. So the data encodes as the chars in order.
        let data: Vec<u8> = (0..17)
            .map(|block: u32| (0..5).fold(0, |value: u32, i: u32| value * 85 + block * 5 + i))
            .flat_map(|value: u32| value.to_be_bytes())
            .collect();
        let test_cases: [(Base85, &str); 3] = [
            (Base85::Z85, z85),
            (Base85::GIT, git),
            (Base85::ASCII85, &ascii85),
        ];
        for (base_85, encoded) in test_cases {
            let result: String = base_85.encode_as_string(&data);
            assert_eq!(result, encoded, "base_85={base_85:?}");
        }
    }
}
