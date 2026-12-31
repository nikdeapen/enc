use crate::{Decoder, Encoder, Error, Validator};
#[cfg(feature = "alloc")]
use crate::{IncrementalEncoder, StringEncoder};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// A decoder that checks the data with `validate` before decoding it.
///
/// It encodes like the decoder it wraps, so a validated config can also encode.
///
/// # Validation
/// - Invalid data fails with `InvalidEncodedData` instead of decoding to unspecified bytes.
/// - Valid data that isn't canonical still decodes, like non-canonical padding or case.
///
/// # Examples
/// ```
/// use enc::Validated;
/// use enc::hex::Hex;
///
/// let hex: Validated<Hex> = Hex::LOWER.validated();
/// assert_eq!(hex.decode_as_vec("4869")?, b"Hi");
/// assert!(hex.decode_as_vec("48zz").is_err());
///
/// // Valid data that isn't canonical still decodes.
/// // Encoding is like the wrapped decoder.
/// assert_eq!(hex.decode_as_vec("4A")?, b"J");
/// assert_eq!(hex.encode_as_string(b"J"), "4a");
/// # Ok::<(), enc::Error>(())
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
pub struct Validated<D> {
    decoder: D,
}

impl<D> Validated<D> {
    //! Construction

    /// Creates a new validated decoder.
    #[must_use]
    pub const fn new(decoder: D) -> Self {
        Self { decoder }
    }
}

impl<D> Validated<D> {
    //! Properties

    /// Gets the decoder.
    #[must_use]
    pub const fn decoder(&self) -> &D {
        &self.decoder
    }

    /// Converts the validated decoder into its inner decoder.
    #[must_use]
    pub fn into_inner(self) -> D {
        self.decoder
    }
}

impl<D: Decoder + Validator> Validated<D> {
    //! Decoding

    /// Gets the length of the decoded `data`, or an upper bound of it.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the decoder can't decode data of the `data` length.
    ///
    /// # Note
    /// - The `data` is not validated, so the length is only right for valid data.
    pub fn decoded_len(&self, data: impl AsRef<[u8]>) -> Result<usize, Error> {
        self.decoder.decoded_len(data.as_ref())
    }

    /// Decodes the `data` into the `target` slice.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid, without a write to the `target`.
    /// - `InsufficientTargetSpace` if the `target` is shorter than the decoded length.
    ///
    /// # Note
    /// - A `target` that is too short for valid data can be partly written.
    pub fn decode_to_slice(
        &self,
        data: impl AsRef<[u8]>,
        target: &mut [u8],
    ) -> Result<usize, Error> {
        let data: &[u8] = data.as_ref();
        self.decoder.validate(data)?;
        self.decoder.decode_to_slice(data, target)
    }

    /// Appends the decoded `data` to the `target` vec.
    ///
    /// Returns the length of the decoded `data`.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid, without a change to the `target`.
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
        self.decoder.validate(data)?;
        self.decoder.decode_to_vec(data, target)
    }

    /// Decodes the `data` as a vec.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        self.decoder.validate(data)?;
        self.decoder.decode_as_vec(data)
    }
}

impl<D: Encoder> Validated<D> {
    //! Encoding

    /// Gets the length of the encoded `data`, or an upper bound of it.
    #[must_use]
    pub fn encoded_len(&self, data: impl AsRef<[u8]>) -> usize {
        self.decoder.encoded_len(data.as_ref())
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
        self.decoder.encode_to_slice(data.as_ref(), target)
    }

    /// Appends the encoded `data` to the `target` vec.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    pub fn encode_to_vec(&self, data: impl AsRef<[u8]>, target: &mut Vec<u8>) -> usize {
        self.decoder.encode_to_vec(data.as_ref(), target)
    }

    /// Encodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn encode_as_vec(&self, data: impl AsRef<[u8]>) -> Vec<u8> {
        self.decoder.encode_as_vec(data.as_ref())
    }
}

#[cfg(feature = "alloc")]
impl<D: StringEncoder> Validated<D> {
    //! Encoding

    /// Appends the encoded `data` to the `target` string.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    pub fn encode_to_string(&self, data: impl AsRef<[u8]>, target: &mut String) -> usize {
        self.decoder.encode_to_string(data.as_ref(), target)
    }

    /// Encodes the `data` as a string.
    ///
    /// # Panics
    /// - If the string would hold more than `isize::MAX` bytes, like any growing string.
    #[must_use]
    pub fn encode_as_string(&self, data: impl AsRef<[u8]>) -> String {
        self.decoder.encode_as_string(data.as_ref())
    }
}

impl<D: Validator> Validated<D> {
    //! Validation

    /// Checks if the `data` is valid.
    #[must_use]
    pub fn is_valid(&self, data: impl AsRef<[u8]>) -> bool {
        self.decoder.is_valid(data.as_ref())
    }

    /// Checks if the `data` is valid, and returns an error if it is not.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is invalid.
    pub fn validate(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        self.decoder.validate(data.as_ref())
    }

    /// Checks if the `data` is canonical.
    #[must_use]
    pub fn is_canonical(&self, data: impl AsRef<[u8]>) -> bool {
        self.decoder.is_canonical(data.as_ref())
    }

    /// Checks if the `data` is canonical, and returns an error if it is not.
    ///
    /// # Errors
    /// - `InvalidEncodedData` if the `data` is not canonical.
    pub fn validate_canonical(&self, data: impl AsRef<[u8]>) -> Result<(), Error> {
        self.decoder.validate_canonical(data.as_ref())
    }
}

impl<D: Encoder> Encoder for Validated<D> {
    fn encoded_len(&self, data: &[u8]) -> usize {
        Validated::encoded_len(self, data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Validated::encode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        Validated::encode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        Validated::encode_as_vec(self, data)
    }
}

#[cfg(feature = "alloc")]
impl<D: StringEncoder> StringEncoder for Validated<D> {
    fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
        Validated::encode_to_string(self, data, target)
    }

    fn encode_as_string(&self, data: &[u8]) -> String {
        Validated::encode_as_string(self, data)
    }
}

impl<D: Decoder + Validator> Decoder for Validated<D> {
    fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
        Validated::decoded_len(self, data)
    }

    fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        Validated::decode_to_slice(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> Result<usize, Error> {
        Validated::decode_to_vec(self, data, target)
    }

    #[cfg(feature = "alloc")]
    fn decode_as_vec(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        Validated::decode_as_vec(self, data)
    }
}

impl<D: Validator> Validator for Validated<D> {
    fn is_valid(&self, data: &[u8]) -> bool {
        Validated::is_valid(self, data)
    }

    fn validate(&self, data: &[u8]) -> Result<(), Error> {
        Validated::validate(self, data)
    }

    fn is_canonical(&self, data: &[u8]) -> bool {
        Validated::is_canonical(self, data)
    }

    fn validate_canonical(&self, data: &[u8]) -> Result<(), Error> {
        Validated::validate_canonical(self, data)
    }
}

#[cfg(feature = "alloc")]
impl<D: IncrementalEncoder> IncrementalEncoder for Validated<D> {
    fn block_len(&self) -> usize {
        self.decoder.block_len()
    }

    fn encode_start(&self, target: &mut Vec<u8>) -> usize {
        self.decoder.encode_start(target)
    }

    fn encode_blocks(&self, blocks: &[u8], target: &mut Vec<u8>) -> usize {
        self.decoder.encode_blocks(blocks, target)
    }

    fn encode_end(&self, last: &[u8], target: &mut Vec<u8>) -> usize {
        self.decoder.encode_end(last, target)
    }
}

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use super::*;
    use crate::Error::InvalidEncodedData;

    /// A coder of decimal digits.
    ///
    /// # Note
    /// - Each digit is one byte of the decoded data.
    /// - It decodes any byte without a check.
    /// - Its encoded and decoded lengths are upper bounds. The default functions must handle that.
    #[must_use]
    #[derive(Copy, Clone, Default)]
    struct Digits;

    impl Encoder for Digits {
        fn encoded_len(&self, data: &[u8]) -> usize {
            data.len() + 2
        }

        fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
            let Some(target): Option<&mut [u8]> = target.get_mut(..data.len()) else {
                return Err(Error::InsufficientTargetSpace);
            };
            for (t, b) in target.iter_mut().zip(data) {
                *t = b.wrapping_add(b'0');
            }
            Ok(data.len())
        }
    }

    impl StringEncoder for Digits {
        fn encode_to_string(&self, data: &[u8], target: &mut String) -> usize {
            let encoded: Vec<u8> = self.encode_as_vec(data);
            target.extend(encoded.iter().map(|c: &u8| char::from(*c)));
            encoded.len()
        }
    }

    impl Decoder for Digits {
        fn decoded_len(&self, data: &[u8]) -> Result<usize, Error> {
            Ok(data.len() + 2)
        }

        fn decode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
            let Some(target): Option<&mut [u8]> = target.get_mut(..data.len()) else {
                return Err(Error::InsufficientTargetSpace);
            };
            for (t, c) in target.iter_mut().zip(data) {
                *t = c.wrapping_sub(b'0');
            }
            Ok(data.len())
        }
    }

    impl Validator for Digits {
        fn is_valid(&self, data: &[u8]) -> bool {
            data.iter().all(u8::is_ascii_digit)
        }

        fn is_canonical(&self, data: &[u8]) -> bool {
            self.is_valid(data)
        }
    }

    /// The `(data, decoded)` test cases, with `None` for invalid data.
    const TEST_CASES: &[(&[u8], Option<&[u8]>)] = &[
        (b"", Some(b"")),
        (b"0", Some(b"\x00")),
        (b"0129", Some(b"\x00\x01\x02\x09")),
        (b"a", None),
        (b"01a9", None),
        (b"012:", None),
    ];

    /// The byte that fills a target before decoding.
    const GUARD: u8 = 0xA5;

    #[test]
    fn encodes_the_test_vectors() {
        let validated: Validated<Digits> = Validated::new(Digits);
        for (expected, data) in TEST_CASES {
            let Some(data): Option<&[u8]> = *data else {
                continue;
            };

            let mut target: Vec<u8> = vec![GUARD; validated.encoded_len(data)];
            let len: usize = validated
                .encode_to_slice(data, &mut target)
                .expect("the target has room");
            assert_eq!(&target[..len], *expected, "data={data:?}");

            let mut target: Vec<u8> = vec![GUARD];
            assert_eq!(
                validated.encode_to_vec(data, &mut target),
                len,
                "data={data:?}"
            );
            assert_eq!(&target[1..], *expected, "data={data:?}");

            let vec: Vec<u8> = Encoder::encode_as_vec(&validated, data);
            assert_eq!(vec, *expected, "data={data:?}");
            let string: String = StringEncoder::encode_as_string(&validated, data);
            assert_eq!(string.as_bytes(), *expected, "data={data:?}");
        }
    }

    #[test]
    fn decodes_to_a_slice() {
        let validated: Validated<Digits> = Validated::new(Digits);
        for (data, expected) in TEST_CASES {
            let mut target: Vec<u8> = vec![GUARD; data.len() + 1];
            match (validated.decode_to_slice(data, &mut target), expected) {
                (Ok(len), Some(expected)) => {
                    assert_eq!(&target[..len], *expected, "data={data:?}");
                    assert_eq!(&target[len..], &[GUARD], "data={data:?}");
                }
                (Err(InvalidEncodedData(_)), None) => {
                    assert!(target.iter().all(|t: &u8| *t == GUARD), "data={data:?}");
                }
                (result, _) => panic!("data={data:?} result={result:?}"),
            }
        }
    }

    #[test]
    fn decodes_to_a_vec_and_as_a_vec() {
        let validated: Validated<Digits> = Validated::new(Digits);
        for (data, expected) in TEST_CASES {
            let mut target: Vec<u8> = vec![GUARD];
            let result: Result<usize, Error> = validated.decode_to_vec(data, &mut target);
            let vec: Result<Vec<u8>, Error> = Decoder::decode_as_vec(&validated, data);
            match (result, vec, expected) {
                (Ok(len), Ok(vec), Some(expected)) => {
                    assert_eq!(len, expected.len(), "data={data:?}");
                    assert_eq!(&target[1..], *expected, "data={data:?}");
                    assert_eq!(vec, *expected, "data={data:?}");
                }
                (Err(InvalidEncodedData(_)), Err(InvalidEncodedData(_)), None) => {
                    assert_eq!(target, [GUARD], "data={data:?}");
                }
                (result, vec, _) => panic!("data={data:?} result={result:?} vec={vec:?}"),
            }
        }
    }

    #[test]
    fn validates_data() {
        let validated: Validated<Digits> = Validated::new(Digits);
        for (data, expected) in TEST_CASES {
            assert_eq!(
                validated.is_valid(data),
                expected.is_some(),
                "data={data:?}"
            );
            assert_eq!(
                validated.is_canonical(data),
                expected.is_some(),
                "data={data:?}"
            );
            match (validated.validate(data), expected) {
                (Ok(()), Some(_)) => {
                    assert!(validated.validate_canonical(data).is_ok(), "data={data:?}");
                }
                (Err(error), None) => {
                    assert_eq!(error.to_string(), "invalid encoded data", "data={data:?}");
                    assert!(validated.validate_canonical(data).is_err(), "data={data:?}");
                }
                (result, _) => panic!("data={data:?} result={result:?}"),
            }
        }
        let _: Digits = validated.into_inner();
    }
}
