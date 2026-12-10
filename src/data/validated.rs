use crate::{Decoder, Error, Validator};
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// A decoder that checks the data with `validate` before decoding it.
///
/// # Validation
/// - Invalid data fails with `InvalidEncodedData` instead of decoding to unspecified bytes.
/// - Valid data that isn't canonical still decodes, like non-canonical padding or case.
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
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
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
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    pub fn decode_as_vec(&self, data: impl AsRef<[u8]>) -> Result<Vec<u8>, Error> {
        let data: &[u8] = data.as_ref();
        self.decoder.validate(data)?;
        self.decoder.decode_as_vec(data)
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

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use crate::Error::InvalidEncodedData;
    use crate::{Decoder, Error, Validated, Validator};

    /// A decoder of decimal digits, one byte per digit, that decodes any byte without a check.
    ///
    /// # Note
    /// - Its decoded length is an upper bound, to test the default functions.
    #[derive(Copy, Clone, Default)]
    struct Digits;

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
    fn decode_to_slice() {
        let validated: Validated<Digits> = Validated::new(Digits);
        for (data, expected) in TEST_CASES {
            let mut target: Vec<u8> = vec![GUARD; data.len() + 1];
            match (validated.decode_to_slice(data, &mut target), expected) {
                (Ok(len), Some(expected)) => {
                    assert_eq!(&target[..len], *expected, "data={data:?}");
                    assert_eq!(&target[len..], &[GUARD], "data={data:?}");
                }
                (Err(InvalidEncodedData { .. }), None) => {
                    assert!(target.iter().all(|t| *t == GUARD), "data={data:?}");
                }
                (result, _) => panic!("data={data:?} result={result:?}"),
            }
        }
    }

    #[test]
    fn decode_to_vec_decode_as_vec() {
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
                (Err(InvalidEncodedData { .. }), Err(InvalidEncodedData { .. }), None) => {
                    assert_eq!(target, [GUARD], "data={data:?}");
                }
                (result, vec, _) => panic!("data={data:?} result={result:?} vec={vec:?}"),
            }
        }
    }

    #[test]
    fn validate() {
        for (data, expected) in TEST_CASES {
            match (Digits.validate(data), expected) {
                (Ok(()), Some(_)) => {}
                (Err(error), None) => {
                    assert_eq!(error.to_string(), "invalid encoded data", "data={data:?}");
                }
                (result, _) => panic!("data={data:?} result={result:?}"),
            }
        }
    }
}
