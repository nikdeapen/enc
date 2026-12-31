use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::IncrementalEncoder;
#[cfg(feature = "alloc")]
use crate::StringEncoder;
use crate::hex::Hex;
use crate::percent::SpecialSet;
use crate::percent::decode::{decode, escape_count};
use crate::percent::encode::{encode, encoded_count};
use crate::percent::special_set::DebugChars;
use crate::percent::validate::{invalid_error, is_canonical, is_valid, non_canonical_error};
use crate::util::{ALPHANUMERIC_BITS, HIGH_NIBBLE_BITS, as_uninit};
use crate::{Case, Decoder, Encoder, Error, IncrementalDecoder, Validated, Validator};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};

/// Responsible for encoding, decoding and validating percent encoded data. (ex: the parts of a URL)
///
/// # Config
/// - The letters, the digits and the chars of the special set are not encoded.
/// - Every other byte is encoded as `%XX`. A form config encodes a space as `+` instead.
///
/// # Form
/// - A form config encodes a space as `+` and decodes a `+` as a space.
/// - HTML form data is encoded like this.
///
/// # Case
/// - The hex chars of each `%XX` are in the case of the config.
/// - The case only applies to encoding and [Self::is_canonical].
/// - Decoding and [Self::is_valid] accept either case.
///
/// # Validation
/// - Decoding decodes every `%XX` whatever the config.
/// - A `%` without 2 hex chars after it decodes as itself.
/// - A form config also decodes a `+` as a space.
/// - Check untrusted data with [Self::is_valid] or [Self::validate] first. Or decode it with
///   [Self::validated].
///
/// # Examples
/// ```
/// use enc::Case;
/// use enc::percent::{Percent, SpecialSet};
///
/// let path: Percent = Percent::new(SpecialSet::from_chars(b"-._~/"), Case::Upper);
/// assert_eq!(path.encode_as_string(b"/a b/c?"), "/a%20b/c%3F");
///
/// assert_eq!(Percent::FORM.encode_as_string(b"a b+c"), "a+b%2Bc");
/// assert_eq!(Percent::FORM.decode_as_vec("a+b%2bc")?, b"a b+c");
/// # Ok::<(), enc::Error>(())
/// ```
#[must_use]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Percent {
    encoding_not_needed: SpecialSet,
    case: Case,
    form: bool,

    /// The bit of the high nibble of each char that isn't escaped, by low nibble.
    pass_bits: [u8; 16],

    /// The bit of the high nibble of each char that is valid as itself, by low nibble.
    valid_bits: [u8; 16],
}

impl Percent {
    //! Constants

    /// The config that encodes all but the unreserved chars of RFC 3986. (the default)
    ///
    /// # Note
    /// - The hex is uppercase.
    /// - The encoded data is valid in the path, the query, the fragment and the user info of a URL.
    /// - Don't use it for the scheme, the host or the port.
    pub const UNRESERVED: Self = Self::new(SpecialSet::from_chars(b"-._~"), Case::Upper);

    /// The form config that encodes all but the letters, the digits and `*-._`.
    ///
    /// # Note
    /// - The hex is uppercase.
    /// - The encoding matches the `application/x-www-form-urlencoded` serializer of the URL
    ///   standard.
    pub const FORM: Self = Self::new_form(SpecialSet::from_chars(b"*-._"), Case::Upper);
}

impl Percent {
    //! Construction

    /// Creates the [Percent].
    ///
    /// # Note
    /// - The letters, the digits and the chars of the `encoding_not_needed` set are not encoded.
    /// - The hex chars of each `%XX` are in the `case`.
    pub const fn new(encoding_not_needed: SpecialSet, case: Case) -> Self {
        let pass_bits: [u8; 16] = Self::plain_bits(encoding_not_needed, b"");
        Self {
            encoding_not_needed,
            case,
            form: false,
            pass_bits,
            valid_bits: pass_bits,
        }
    }

    /// Creates the [Percent].
    ///
    /// # Note
    /// - It's a form config. It encodes a space as `+` and decodes a `+` as a space.
    /// - The letters, the digits and the chars of the `encoding_not_needed` set are not encoded.
    /// - The hex chars of each `%XX` are in the `case`.
    /// - The space and `+` are removed from the set. So a `+` in the data is encoded as `%2B`.
    pub const fn new_form(encoding_not_needed: SpecialSet, case: Case) -> Self {
        let mut encoding_not_needed: SpecialSet = encoding_not_needed;
        encoding_not_needed.remove(b' ');
        encoding_not_needed.remove(b'+');
        Self {
            encoding_not_needed,
            case,
            form: true,
            pass_bits: Self::plain_bits(encoding_not_needed, b" "),
            valid_bits: Self::plain_bits(encoding_not_needed, b"+"),
        }
    }

    /// Creates a copy of this config with another case.
    pub const fn with_case(self, case: Case) -> Self {
        Self { case, ..self }
    }

    /// Creates the bits of the letters, the digits, the chars of a set and the extra chars.
    ///
    /// # Note
    /// - They are the bits of the high nibbles, by low nibble.
    const fn plain_bits(set: SpecialSet, extra: &[u8]) -> [u8; 16] {
        let mut bits: [u8; 16] = ALPHANUMERIC_BITS;
        set.add_nibble_bits(&mut bits);
        SpecialSet::from_chars(extra).add_nibble_bits(&mut bits);
        bits
    }
}

impl Default for Percent {
    fn default() -> Self {
        Self::UNRESERVED
    }
}

impl Percent {
    //! Properties

    /// Gets the special chars that are not encoded.
    pub const fn encoding_not_needed(&self) -> SpecialSet {
        self.encoding_not_needed
    }

    /// Gets the case.
    pub const fn case(&self) -> Case {
        self.case
    }

    /// Checks if this is a form config.
    ///
    /// # Note
    /// - A form config encodes a space as `+` and decodes a `+` as a space.
    #[must_use]
    pub const fn is_form(&self) -> bool {
        self.form
    }

    /// Checks if a byte is escaped as `%XX`.
    ///
    /// # Note
    /// - A form config encodes a space as `+`. So it doesn't escape a space.
    #[inline(always)]
    #[must_use]
    pub const fn is_escaped(&self, c: u8) -> bool {
        !self.is_in_bits(self.pass_bits(), c)
    }

    /// Gets the hex config in the case of this config.
    #[inline(always)]
    pub(super) const fn hex(&self) -> Hex {
        Hex::new(self.case)
    }

    /// Checks if a char is valid as itself, outside an escape.
    #[inline(always)]
    pub(super) const fn is_valid_plain(&self, c: u8) -> bool {
        self.is_in_bits(self.valid_bits(), c)
    }

    /// Gets the char that a byte is encoded as when it isn't escaped as `%XX`.
    ///
    /// # Note
    /// - It's the byte itself. Or it's a `+` for a space with a form config.
    #[inline(always)]
    pub(super) const fn plain_char(&self, c: u8) -> u8 {
        c ^ ((c == b' ') as u8 * self.plus_xor())
    }

    /// Gets the byte that a char decodes as outside an escape.
    ///
    /// # Note
    /// - It's the char itself. Or it's a space for a `+` with a form config.
    #[inline(always)]
    pub(super) const fn plain_byte(&self, c: u8) -> u8 {
        c ^ ((c == b'+') as u8 * self.plus_xor())
    }

    /// Gets the xor that turns a space into a `+` and back.
    ///
    /// # Note
    /// - It's `0` if this isn't a form config.
    #[inline(always)]
    pub(super) const fn plus_xor(&self) -> u8 {
        self.form as u8 * (b' ' ^ b'+')
    }

    /// Gets the bit of the high nibble of each char that isn't escaped, by low nibble.
    ///
    /// # Note
    /// - A char isn't escaped if the bits of its low nibble have the bit `1 << high nibble`.
    #[inline(always)]
    pub(super) const fn pass_bits(&self) -> &[u8; 16] {
        &self.pass_bits
    }

    /// Gets the bit of the high nibble of each char that is valid as itself, by low nibble.
    ///
    /// # Note
    /// - These are the [Self::pass_bits()]. A form config has the `+` instead of the space.
    #[inline(always)]
    pub(super) const fn valid_bits(&self) -> &[u8; 16] {
        &self.valid_bits
    }

    /// Checks if the bits have the bit of the high nibble of a char, by its low nibble.
    #[inline(always)]
    const fn is_in_bits(&self, bits: &[u8; 16], c: u8) -> bool {
        bits[(c & 0x0F) as usize] & HIGH_NIBBLE_BITS[(c >> 4) as usize] != 0
    }
}

impl Percent {
    //! Encoding

    /// Gets an upper bound of the length of `len` bytes encoded.
    ///
    /// # Note
    /// - It's `usize::MAX` if the bound overflows. No target can hold that.
    /// - The bound is 3 chars per byte. That's the length if every byte is escaped.
    #[must_use]
    pub const fn encoded_len_for(&self, len: usize) -> usize {
        len.saturating_mul(3)
    }

    /// Gets the length of the encoded data.
    ///
    /// # Note
    /// - It's `usize::MAX` if the length overflows. No target can hold that.
    #[must_use]
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        self.checked_encoded_len(data.as_ref())
            .unwrap_or(usize::MAX)
    }

    /// Encodes the data into a slice and gets the encoded length.
    ///
    /// # Errors
    /// - [Error::InsufficientTargetSpace] if the `target` is shorter than the encoded length.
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
        if encoded_len == data.len() && !self.is_form() {
            target.copy_from_slice(data);
        } else {
            // SAFETY: The encoding only writes initialized bytes.
            encode(self, data, unsafe { as_uninit(target) });
        }
        Ok(encoded_len)
    }

    /// Appends the encoded data to a vec and gets the encoded length.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        let data: &[u8] = data.as_ref();
        let encoded_len: usize = self.encoded_len(data);
        if encoded_len == data.len() && !self.is_form() {
            target.extend_from_slice(data);
        } else {
            target.reserve(encoded_len);
            self.encode_to_spare(data, encoded_len, target);
        }
        encoded_len
    }

    /// Encodes the data as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        let data: &[u8] = data.as_ref();
        let encoded_len: usize = self.encoded_len(data);
        if encoded_len == data.len() && !self.is_form() {
            return data.to_vec();
        }
        let mut vec: Vec<u8> = Vec::with_capacity(encoded_len);
        self.encode_to_spare(data, encoded_len, &mut vec);
        vec
    }

    /// Appends the encoded data to a string and gets the encoded length.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        // SAFETY: The encoded data is ASCII. So the appended bytes are valid UTF-8.
        self.encode_to_vec(data, unsafe { target.as_mut_vec() })
    }

    /// Encodes the data as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        // SAFETY: The encoded data is ASCII. So the bytes are valid UTF-8.
        unsafe { String::from_utf8_unchecked(self.encode_as_vec(data)) }
    }

    /// Gets the length of the encoded data.
    ///
    /// # Note
    /// - It's `None` if the length overflows.
    fn checked_encoded_len(&self, data: &[u8]) -> Option<usize> {
        encoded_count(self, data)
            .checked_mul(2)?
            .checked_add(data.len())
    }

    /// Encodes the data into the spare capacity of a vec.
    ///
    /// # Note
    /// - The `target` must have room for the `encoded_len`.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn encode_to_spare(&self, data: &[u8], encoded_len: usize, target: &mut Vec<u8>) {
        encode(self, data, &mut target.spare_capacity_mut()[..encoded_len]);
        // SAFETY: The encoding wrote every byte of the reserved tail.
        unsafe { target.set_len(target.len() + encoded_len) };
    }
}

impl Percent {
    //! Decoding

    /// Gets the length of the decoded data.
    ///
    /// # Note
    /// - This never fails. Any data decodes.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        Ok(data.len() - escape_count(data) * 2)
    }

    /// Decodes the data into a slice and gets the decoded length.
    ///
    /// # Errors
    /// - [Error::InsufficientTargetSpace] if the `target` is shorter than the decoded length.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        // The kernels write whole blocks.
        // So the `target` is cut to the decoded length to keep them from writing past it.
        let len: usize = self.decoded_len(data)?;
        let Some(target): Option<&mut [u8]> = target.get_mut(..len) else {
            return Err(InsufficientTargetSpace);
        };
        if len == data.len() && !self.is_form() {
            target.copy_from_slice(data);
            return Ok(len);
        }
        // SAFETY: The decoding only writes initialized bytes.
        Ok(decode(self, data, unsafe { as_uninit(target) }))
    }

    /// Appends the decoded data to a vec and gets the decoded length.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    ///
    /// # Note
    /// - This never fails. Any data decodes.
    #[cfg(feature = "alloc")]
    pub fn decode_to_vec(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        // The decoded data is at most as long as the `data`.
        // So this skips counting the decoded length.
        target.reserve(data.len());
        Ok(self.decode_to_spare(data, target))
    }

    /// Decodes the data as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes.
    ///
    /// # Note
    /// - This never fails. Any data decodes.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        let mut vec: Vec<u8> = Vec::with_capacity(data.len());
        self.decode_to_spare(data, &mut vec);
        Ok(vec)
    }

    /// Decodes the data into the spare capacity of a vec and gets the decoded length.
    ///
    /// # Note
    /// - The `target` must have room for the `data` length.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    fn decode_to_spare(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        let decoded_len: usize = decode(self, data, &mut target.spare_capacity_mut()[..data.len()]);
        // SAFETY: The decoding wrote the first `decoded_len` bytes of the reserved tail.
        unsafe { target.set_len(target.len() + decoded_len) };
        decoded_len
    }
}

impl Percent {
    //! Validation

    /// Checks if the data is valid.
    ///
    /// # Note
    /// - Valid data is chars the encoding writes as themselves and `%XX` hex in either case.
    /// - In form encoding, a `+` is valid for a space and a raw space is not.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        is_valid(self, data.as_ref())
    }

    /// Checks that the data is valid.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the data is invalid by [Self::is_valid].
    ///
    /// # Note
    /// - With `alloc` enabled, the error names the first invalid char or escape.
    pub fn validate(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_valid(data) {
            Ok(())
        } else {
            Err(invalid_error(self, data))
        }
    }

    /// Checks if the data is canonical.
    ///
    /// # Note
    /// - Canonical data is valid and has hex in the case of this config. Only the bytes that this
    ///   config escapes are escaped.
    /// - It is exactly what the encoding produces. So it round-trips byte for byte.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        is_canonical(self, data.as_ref())
    }

    /// Checks that the data is canonical.
    ///
    /// # Errors
    /// - [Error::InvalidEncodedData] if the data isn't canonical by [Self::is_canonical].
    ///
    /// # Note
    /// - With `alloc` enabled, the error says why. It has the reason of [Self::validate] or names
    ///   the first escape that isn't canonical.
    pub fn validate_canonical(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        let data: &[u8] = data.as_ref();
        if self.is_canonical(data) {
            Ok(())
        } else {
            Err(non_canonical_error(self, data))
        }
    }

    /// Creates a decoder that checks the data with [Self::validate] first.
    pub const fn validated(self) -> Validated<Self> {
        Validated::new(self)
    }
}

impl Encoder for Percent {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Percent::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Percent::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Percent::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Percent::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl StringEncoder for Percent {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Percent::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Percent::encode_as_string(self, data)
    }
}

impl Decoder for Percent {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Percent::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Percent::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Percent::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Percent::decode_as_vec(self, data)
    }
}

impl Validator for Percent {
    fn is_valid(&self, data: &[u8]) -> bool {
        Percent::is_valid(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Percent::is_canonical(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Percent::validate(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Percent::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl IncrementalEncoder for Percent {
    fn block_len(&self) -> usize {
        1
    }
}

impl IncrementalDecoder for Percent {
    fn decodable_len(&self, data: &[u8]) -> usize {
        // A `%` near the end may be the start of an escape that the data after it finishes.
        match data {
            [.., b'%'] => data.len() - 1,
            [.., b'%', _] => data.len() - 2,
            _ => data.len(),
        }
    }
}

impl Debug for Percent {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let encoding_not_needed: DebugChars = DebugChars {
            set: self.encoding_not_needed,
        };
        f.debug_struct("Percent")
            .field("encoding_not_needed", &encoding_not_needed)
            .field("case", &self.case)
            .field("form", &self.form)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the data with a byte that isn't in an escape.
    ///
    /// # Note
    /// - The byte `b` is at the index `i`.
    fn assert_plain_byte(data: &[u8], b: u8, i: usize) {
        let percent: Percent = Percent::UNRESERVED;
        let valid: bool = !percent.is_escaped(b);
        let len: usize = data.len();
        assert_eq!(percent.is_valid(data), valid, "b={b:#04X} len={len} i={i}");
        assert_eq!(
            percent.is_canonical(data),
            valid,
            "b={b:#04X} len={len} i={i}"
        );
    }

    /// Checks the data with a byte that is in an escape.
    ///
    /// # Note
    /// - The escape is at the index `i`. Its 1st hex char is a `2`.
    /// - The byte `b` is the 2nd hex char.
    fn assert_escaped_byte(data: &[u8], b: u8, i: usize) {
        let percent: Percent = Percent::UNRESERVED;
        let valid: bool = b.is_ascii_hexdigit();
        // The `-` and `.` chars are `%2D` and `%2E`. They don't need encoding.
        let canonical: bool = (b.is_ascii_digit() || (b'A'..=b'C').contains(&b)) || b == b'F';
        let len: usize = data.len();
        assert_eq!(percent.is_valid(data), valid, "b={b:#04X} len={len} i={i}");
        assert_eq!(
            percent.is_canonical(data),
            canonical,
            "b={b:#04X} len={len} i={i}"
        );
    }

    #[test]
    fn builds_each_constant() {
        assert_eq!(Percent::default(), Percent::UNRESERVED);
        assert_eq!(Percent::UNRESERVED.case(), Case::Upper);
        assert_eq!(
            Percent::UNRESERVED.encoding_not_needed(),
            SpecialSet::from_chars(b"-._~")
        );
        assert_eq!(
            format!("{:?}", Percent::UNRESERVED),
            "Percent { encoding_not_needed: \"-._~\", case: Upper, form: false }"
        );
    }

    #[test]
    fn checks_which_bytes_are_escaped() {
        let set: SpecialSet = SpecialSet::from_chars(b" +/");
        let percent: Percent = Percent::new(set, Case::Lower);
        for c in 0u8..=255 {
            let expected: bool = !c.is_ascii_alphanumeric() && !set.contains(c);
            assert_eq!(percent.is_escaped(c), expected, "c={c:#04X}");

            let expected: bool = !c.is_ascii_alphanumeric() && !b"-._~".contains(&c);
            assert_eq!(Percent::UNRESERVED.is_escaped(c), expected, "c={c:#04X}");
        }
    }

    #[test]
    fn copies_the_config_with_another_case() {
        assert_eq!(
            Percent::UNRESERVED.with_case(Case::Lower).case(),
            Case::Lower
        );
        assert_eq!(Percent::FORM.with_case(Case::Lower).case(), Case::Lower);
        assert!(Percent::FORM.with_case(Case::Lower).is_form());
    }

    #[test]
    fn builds_a_form_config() {
        let percent: Percent = Percent::new_form(SpecialSet::from_chars(b" +*"), Case::Lower);
        assert!(percent.is_form());
        assert!(!Percent::UNRESERVED.is_form());
        assert_eq!(percent.encoding_not_needed(), SpecialSet::from_chars(b"*"));
        assert_eq!(Percent::FORM.case(), Case::Upper);
        assert_eq!(
            Percent::FORM.encoding_not_needed(),
            SpecialSet::from_chars(b"*-._")
        );
        for c in 0u8..=255 {
            let expected: bool = !c.is_ascii_alphanumeric() && !b" *-._".contains(&c);
            assert_eq!(Percent::FORM.is_escaped(c), expected, "c={c:#04X}");
        }
    }

    #[test]
    fn bounds_the_encoded_len_of_a_len() {
        const LEN: usize = Percent::UNRESERVED.encoded_len_for(2);
        assert_eq!(LEN, 6);

        let test_cases: &[(usize, usize)] = &[
            // (len, encoded_len_for)
            (0, 0),
            (1, 3),
            (100, 300),
            (usize::MAX / 3 - 1, usize::MAX - 3),
            (usize::MAX / 3 + 1, usize::MAX),
            (usize::MAX, usize::MAX),
        ];
        for (len, bound) in test_cases {
            assert_eq!(
                Percent::UNRESERVED.encoded_len_for(*len),
                *bound,
                "len={len}"
            );
        }

        // Every byte is within the bound. Only an escaped byte reaches it.
        for percent in [Percent::UNRESERVED, Percent::FORM] {
            let bound: usize = percent.encoded_len_for(1);
            for b in 0u8..=255 {
                let len: usize = percent.encoded_len([b]);
                assert!(len <= bound, "percent={percent:?} b={b:#04X}");
                assert_eq!(
                    len == bound,
                    percent.is_escaped(b),
                    "percent={percent:?} b={b:#04X}"
                );
            }
        }
    }

    #[test]
    fn gets_the_encoded_len_and_the_decoded_len() {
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
            assert_eq!(
                percent.decoded_len(data).expect("any data decodes"),
                *decoded_len,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn encodes_to_a_slice() {
        let mut target: [u8; 6] = [0xA5; 6];
        let result: Result<usize, Error> = Percent::UNRESERVED.encode_to_slice("a b", &mut target);
        assert_eq!(result.expect("the target has room"), 5);
        assert_eq!(&target, b"a%20b\xA5");

        let result: Result<usize, Error> = Percent::UNRESERVED.encode_to_slice("a  b", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn decodes_to_a_slice() {
        // A target as long as the data, a target as long as the decoded data and a shorter target.
        let percent: Percent = Percent::UNRESERVED;
        let mut target: [u8; 18] = [0xA5; 18];
        assert_eq!(
            percent
                .decode_to_slice("%41%41%41%41%41%41", &mut target)
                .expect("the target has room"),
            6
        );
        assert_eq!(&target[..6], b"AAAAAA");
        assert_eq!(
            target[6..],
            [0xA5; 12],
            "the bytes past the decoded data were written"
        );

        let mut target: [u8; 3] = [0xA5; 3];
        assert_eq!(
            percent
                .decode_to_slice("a%20b", &mut target)
                .expect("the target has room"),
            3
        );
        assert_eq!(&target, b"a b");

        let mut target: [u8; 2] = [0xA5; 2];
        let result: Result<usize, Error> = percent.decode_to_slice("a%20b", &mut target);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }

    #[test]
    fn checks_if_data_is_valid_and_canonical() {
        let lower: Percent = Percent::new(SpecialSet::from_chars(b"+-."), Case::Lower);
        let upper: Percent = Percent::new(SpecialSet::from_chars(b"+-."), Case::Upper);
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
    fn checks_if_form_data_is_valid_and_canonical() {
        let test_cases: &[(&str, bool, bool)] = &[
            // (data, is_valid, is_canonical)
            ("", true, true),
            ("+", true, true),
            ("a+b", true, true),
            (" ", false, false),
            ("%20", true, false),
            ("%2B", true, true),
            ("%2b", true, false),
            ("*-._", true, true),
            ("~", false, false),
            ("%7E", true, true),
        ];
        for (data, valid, canonical) in test_cases {
            assert_eq!(Percent::FORM.is_valid(data), *valid, "data={data:?}");
            assert_eq!(
                Percent::FORM.is_canonical(data),
                *canonical,
                "data={data:?}"
            );
        }
    }

    #[test]
    fn checks_every_byte() {
        // Every byte value at a few positions of a few blocks of data.
        // Each is alone and at the end of an escape.
        for b in 0u8..=255 {
            for len in [1, 2, 15, 16, 17, 63, 64, 65, 100] {
                for i in [0, len / 2, len - 1] {
                    let mut data: Vec<u8> = vec![b'z'; len];
                    data[i] = b;
                    assert_plain_byte(&data, b, i);

                    data.splice(i..=i, *b"%20");
                    data[i + 2] = b;
                    assert_escaped_byte(&data, b, i);
                }
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_every_byte_as_canonical() {
        let lower: Percent = Percent::new(SpecialSet::from_chars(b"+-."), Case::Lower);
        for percent in [Percent::UNRESERVED, lower, Percent::FORM] {
            for b in 0u8..=255 {
                let encoded: String = percent.encode_as_string([b]);
                assert!(
                    percent.is_canonical(&encoded),
                    "percent={percent:?} b={b:#04X}"
                );
                assert_eq!(
                    percent.decode_as_vec(&encoded).expect("the data is valid"),
                    [b],
                    "percent={percent:?} b={b:#04X}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_as_a_string_and_decodes_as_a_vec() {
        assert_eq!(
            Percent::UNRESERVED.encode_as_string("a b/你"),
            "a%20b%2F%E4%BD%A0"
        );
        assert_eq!(Percent::UNRESERVED.encode_as_string(b"\x00\xFF"), "%00%FF");
        assert_eq!(
            Percent::UNRESERVED
                .decode_as_vec("a%20b%2f%E4%BD%A0")
                .expect("the data is valid"),
            "a b/你".as_bytes()
        );
        assert_eq!(Percent::FORM.encode_as_string("a b+c"), "a+b%2Bc");
        assert_eq!(
            Percent::FORM
                .decode_as_vec("a+b%2Bc%20")
                .expect("the data is valid"),
            b"a b+c "
        );
    }

    #[test]
    #[cfg(feature = "dev")]
    fn encodes_the_test_vectors() {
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
        let percent: Percent = Percent::new(SpecialSet::from_chars(b"+-."), Case::Upper);
        crate::test::test_string_encoder(&percent, test_cases);

        let test_cases: &[(&str, &str)] = &[
            ("", ""),
            (" ", "+"),
            ("+", "%2B"),
            ("a b+c", "a+b%2Bc"),
            ("*-._~", "*-._%7E"),
            ("the quick brown fox+", "the+quick+brown+fox%2B"),
        ];
        crate::test::test_string_encoder(&Percent::FORM, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn decodes_the_test_vectors() {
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

        let test_cases: &[(&str, &str)] = &[
            ("", ""),
            ("+", " "),
            ("%2B", "+"),
            ("%20", " "),
            (" ", " "),
            ("a+b%2Bc", "a b+c"),
            ("the+quick+brown+fox%2B", "the quick brown fox+"),
        ];
        crate::test::test_decoder(&Percent::FORM, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn round_trips_random_data() {
        let lower: Percent = Percent::new(SpecialSet::from_chars(b"+-."), Case::Lower);
        crate::test::test_round_trip(&Percent::UNRESERVED, &Percent::UNRESERVED, 200);
        crate::test::test_round_trip(&lower, &lower, 200);
        crate::test::test_round_trip(&Percent::FORM, &Percent::FORM, 200);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn validates_data() {
        let test_cases: &[(&str, bool)] =
            &[("", true), ("a%20", true), ("a%2", false), (" ", false)];
        crate::test::test_validator(&Percent::UNRESERVED, test_cases);

        let test_cases: &[(&str, bool)] = &[("a+b", true), ("a b", false), ("a%20", true)];
        crate::test::test_validator(&Percent::FORM, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_not_canonical() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"a%2", Some(1), "the '%' is not followed by 2 hex chars"),
            (b"a%2fb", Some(3), "not canonical: lowercase char 'f'"),
            (
                b"a%41b",
                Some(1),
                "not canonical: the escape is of char 'A', which the encoding does not escape",
            ),
        ];
        crate::test::test_non_canonical_reasons(&Percent::UNRESERVED, test_cases);

        let test_cases: &[(&[u8], bool)] = &[
            (b"", true),
            (b"a%2Fb", true),
            (b"a%2fb", false),
            (b"a%41b", false),
        ];
        crate::test::test_canonical(&Percent::UNRESERVED, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn names_why_data_is_invalid() {
        let test_cases: &[(&[u8], Option<usize>, &str)] = &[
            (b"a%2", Some(1), "the '%' is not followed by 2 hex chars"),
            (b"a%2g", Some(1), "the '%' is not followed by 2 hex chars"),
            (b"%%41", Some(0), "the '%' is not followed by 2 hex chars"),
            (b"a/b", Some(1), "invalid char '/'"),
            (b"a+b", Some(1), "invalid char '+'"),
            (b"a\xC3\xA9", Some(1), "invalid byte 0xC3"),
        ];
        crate::test::test_invalid_reasons(&Percent::UNRESERVED, test_cases);

        let test_cases: &[(&[u8], Option<usize>, &str)] =
            &[(b"a+b c", Some(3), "invalid char ' '")];
        crate::test::test_invalid_reasons(&Percent::FORM, test_cases);
    }

    #[test]
    #[cfg(feature = "dev")]
    fn codes_data_in_parts() {
        for percent in [Percent::UNRESERVED, Percent::FORM] {
            crate::test::test_incremental(&percent, 20);
        }
        let test_cases: &[&str] = &[
            "", "%", "%4", "%41", "%41%4", "%%41", "a%2", "a%2B", "+%2B+", "%zz", "%4%41", "a%",
        ];
        crate::test::test_incremental_decoder(&Percent::UNRESERVED, test_cases);
        crate::test::test_incremental_decoder(&Percent::FORM, test_cases);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn copies_data_that_needs_no_encoding() {
        // This covers the copies of the whole data and the SIMD paths for blocks of plain chars.
        let percent: Percent = Percent::UNRESERVED;
        let plain: String = "abcdefghijklmnopqrstuvwxyz0123456789-._~".repeat(4);
        assert_eq!(percent.encode_as_string(&plain), plain);
        let mut target: Vec<u8> = vec![0; plain.len()];
        assert_eq!(
            percent
                .encode_to_slice(&plain, &mut target)
                .expect("the target has room"),
            plain.len()
        );
        assert_eq!(target, plain.as_bytes());
        assert_eq!(
            percent
                .decode_to_slice(&plain, &mut target)
                .expect("the target has room"),
            plain.len()
        );
        assert_eq!(target, plain.as_bytes());
        assert!(percent.is_valid(&plain));
        assert!(percent.is_canonical(&plain));
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn encodes_the_spaces_of_plain_form_data() {
        // A form config encodes a space as `+` even when no byte is encoded as `%XX`.
        let form_plain: String = "hello world from form encoding 1234567890 ".repeat(4);
        let form_encoded: String = form_plain.replace(' ', "+");
        assert_eq!(Percent::FORM.encode_as_string(&form_plain), form_encoded);
        assert_eq!(
            Percent::FORM
                .decode_as_vec(&form_encoded)
                .expect("the data is valid"),
            form_plain.as_bytes()
        );
        assert!(Percent::FORM.is_canonical(&form_encoded));
        assert!(!Percent::FORM.is_valid(&form_plain));
    }
}
