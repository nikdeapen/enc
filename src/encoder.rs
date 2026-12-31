use crate::Error;
#[cfg(feature = "alloc")]
use crate::util::TruncateOnDrop;
#[cfg(feature = "alloc")]
use alloc::boxed::Box;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

/// Responsible for encoding binary data.
///
/// # Note
/// - Any data can be encoded, so encoding only fails when a target slice is too short.
///
/// # Examples
/// ```
/// use enc::Encoder;
/// use enc::base_64::Base64;
/// use enc::hex::Hex;
///
/// fn encode(encoder: &impl Encoder, data: &[u8]) -> Vec<u8> {
///     encoder.encode_as_vec(data)
/// }
///
/// assert_eq!(encode(&Hex::LOWER, b"Hi!"), b"486921");
/// assert_eq!(encode(&Base64::STANDARD, b"Hi!"), b"SGkh");
///
/// let mut target: [u8; 4] = [0; 4];
/// let len: usize = Base64::STANDARD.encode_to_slice(b"Hi!", &mut target)?;
/// assert_eq!(&target[..len], b"SGkh");
/// assert!(Base64::STANDARD.encode_to_slice(b"Hi!", &mut target[..3]).is_err());
/// # Ok::<(), enc::Error>(())
/// ```
pub trait Encoder {
    /// Gets the length of the encoded `data`, or an upper bound of it.
    ///
    /// It's at least the number of bytes `encode_to_slice` writes for the same `data`.
    ///
    /// Returns `usize::MAX` if the length overflows, which no target can hold.
    ///
    /// # Note
    /// - Most formats get the exact length, but some only know it once they encode, like base-58.
    #[must_use]
    fn encoded_len(&self, data: &[u8]) -> usize;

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
    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error>;

    /// Appends the encoded `data` to the `target` vec.
    ///
    /// Returns the length of the encoded `data`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        let original_len: usize = target.len();
        let max_len: usize = self.encoded_len(data);
        target.resize(original_len.saturating_add(max_len), 0);
        let mut guard: TruncateOnDrop = TruncateOnDrop {
            target,
            len: original_len,
        };
        let result: Result<usize, Error> =
            self.encode_to_slice(data, &mut guard.target[original_len..]);
        debug_assert!(result.is_ok());
        let encoded_len: usize = result.unwrap_or(0);
        debug_assert!(encoded_len <= max_len);
        let encoded_len: usize = encoded_len.min(max_len);
        guard.len = original_len + encoded_len;
        encoded_len
    }

    /// Encodes the `data` as a vec.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    #[cfg(feature = "alloc")]
    #[must_use]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        let mut vec: Vec<u8> = Vec::default();
        self.encode_to_vec(data, &mut vec);
        vec
    }
}

impl<T: Encoder + ?Sized> Encoder for &T {
    fn encoded_len(&self, data: &[u8]) -> usize {
        (**self).encoded_len(data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        (**self).encode_to_slice(data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_to_vec(data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        (**self).encode_as_vec(data)
    }
}

impl<T: Encoder + ?Sized> Encoder for &mut T {
    fn encoded_len(&self, data: &[u8]) -> usize {
        (**self).encoded_len(data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        (**self).encode_to_slice(data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_to_vec(data, target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        (**self).encode_as_vec(data)
    }
}

#[cfg(feature = "alloc")]
impl<T: Encoder + ?Sized> Encoder for Box<T> {
    fn encoded_len(&self, data: &[u8]) -> usize {
        (**self).encoded_len(data)
    }

    fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
        (**self).encode_to_slice(data, target)
    }

    fn encode_to_vec(&self, data: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_to_vec(data, target)
    }

    fn encode_as_vec(&self, data: &[u8]) -> Vec<u8> {
        (**self).encode_as_vec(data)
    }
}

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use super::*;
    use crate::Error::InsufficientTargetSpace;

    /// An encoder that copies the data.
    ///
    /// # Note
    /// - It tests the default functions of [Encoder].
    /// - Its [Encoder::encoded_len] is an upper bound.
    struct CopyEncoder;

    impl Encoder for CopyEncoder {
        fn encoded_len(&self, data: &[u8]) -> usize {
            data.len() + 2
        }

        fn encode_to_slice(&self, data: &[u8], target: &mut [u8]) -> Result<usize, Error> {
            let Some(target): Option<&mut [u8]> = target.get_mut(..data.len()) else {
                return Err(InsufficientTargetSpace);
            };
            target.copy_from_slice(data);
            Ok(data.len())
        }
    }

    #[test]
    fn encodes_to_a_vec_and_as_a_vec() {
        let test_cases: &[(&[u8], &[u8], &[u8])] = &[
            (b"", b"", b""),
            (b"", b"data", b"data"),
            (b"prefix", b"", b"prefix"),
            (b"prefix", b"data", b"prefixdata"),
        ];

        for (prefix, data, expected) in test_cases {
            let mut target: Vec<u8> = prefix.to_vec();
            assert_eq!(
                CopyEncoder.encode_to_vec(data, &mut target),
                data.len(),
                "prefix={prefix:?} data={data:?}"
            );
            assert_eq!(&target, expected, "prefix={prefix:?} data={data:?}");
            assert_eq!(
                &CopyEncoder.encode_as_vec(data),
                data,
                "prefix={prefix:?} data={data:?}"
            );
        }
    }

    #[test]
    fn encodes_through_references_and_boxes() {
        let encoder: &dyn Encoder = &CopyEncoder;
        assert_eq!(encode(encoder), b"data");
        assert_eq!(encode(&CopyEncoder), b"data");

        let mut owned: CopyEncoder = CopyEncoder;
        let encoder_mut: &mut dyn Encoder = &mut owned;
        assert_eq!(encode(encoder_mut), b"data");

        let boxed: Box<dyn Encoder> = Box::new(CopyEncoder);
        assert_eq!(encode(boxed), b"data");
    }

    /// Encodes the word `data`.
    fn encode(encoder: impl Encoder) -> Vec<u8> {
        encoder.encode_as_vec(b"data")
    }
}
