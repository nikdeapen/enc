use crate::Error::InsufficientTargetSpace;
#[cfg(feature = "alloc")]
use crate::util::append_to_vec_with_unchecked;
use crate::util::as_uninit;
use crate::{EncodedLen, Error};
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::mem::MaybeUninit;

/// A value that can encode itself to a slice.
///
/// # Examples
/// ```
/// use enc::EncodeToSlice;
/// use enc::var_int::VarInt32;
///
/// let mut target: [u8; 5] = [0; 5];
/// let len: usize = VarInt32::from(300u32).encode_to_slice(&mut target)?;
/// assert_eq!(&target[..len], b"\xAC\x02");
///
/// let mut vec: Vec<u8> = vec![0x01];
/// VarInt32::from(300u32).append_to_vec(&mut vec)?;
/// assert_eq!(vec, b"\x01\xAC\x02");
/// # Ok::<(), enc::Error>(())
/// ```
pub trait EncodeToSlice: EncodedLen {
    /// Encodes the value to the start of the `target` slice, without checking its length.
    ///
    /// Returns the length of the encoded value.
    ///
    /// # Note
    /// - The length is checked once, by `encoded_len`, so encoding the value can't fail.
    ///
    /// # Safety
    /// - The caller ensures the `target` is at least as long as the `encoded_len` of the value.
    /// - The impl initializes every byte of the `encoded_len` at the start of the `target`, writes no uninitialized bytes, touches no other byte, and returns that length.
    /// - `EncodedLen` is an `unsafe trait`, so its impl answers for the impl of this function.
    unsafe fn encode_to_slice_unchecked(&self, target: &mut [MaybeUninit<u8>]) -> usize;

    /// Encodes the value to the start of the `target` slice.
    ///
    /// Returns the length of the encoded value.
    ///
    /// # Errors
    /// - `InsufficientTargetSpace` if the `target` is shorter than the encoded length, without a write to it.
    /// - Any error of `encoded_len`, like `InvalidValue`.
    fn encode_to_slice(&self, target: &mut [u8]) -> Result<usize, Error> {
        let encoded_len: usize = self.encoded_len()?;
        if encoded_len > target.len() {
            Err(InsufficientTargetSpace)
        } else {
            // SAFETY: The `target` holds the `encoded_len`, and `encode_to_slice_unchecked` writes only initialized bytes.
            let also_encoded_len: usize =
                unsafe { self.encode_to_slice_unchecked(as_uninit(target)) };
            debug_assert_eq!(encoded_len, also_encoded_len);
            Ok(encoded_len)
        }
    }

    /// Appends the encoded value to the `target` vec.
    ///
    /// Returns the length of the encoded value.
    ///
    /// # Errors
    /// - Any error of `encoded_len`, like `InvalidValue`, without a change to the `target`.
    /// - `IntegerOverflow` if the length of the vec would overflow.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    ///
    /// # Note
    /// - The value is encoded into the spare capacity of the `target` vec, which is not filled with zeros first.
    #[cfg(feature = "alloc")]
    fn append_to_vec(&self, target: &mut Vec<u8>) -> Result<usize, Error> {
        // SAFETY: The `encode_to_slice_unchecked` function is given exactly `encoded_len` bytes.
        // It initializes every one of them, which the `unsafe impl` of `EncodedLen` answers for.
        unsafe {
            append_to_vec_with_unchecked(
                target,
                || self.encoded_len(),
                |_, t| Ok(self.encode_to_slice_unchecked(t)),
            )
        }
    }

    /// Encodes the value as a vec. Returns the vec.
    ///
    /// # Errors
    /// - Any error of `encoded_len`, like `InvalidValue`.
    ///
    /// # Panics
    /// - If the vec would hold more than `isize::MAX` bytes, like any vec that grows that far.
    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self) -> Result<Vec<u8>, Error> {
        let encoded_len: usize = self.encoded_len()?;
        // The exact capacity skips the grow path of the vec, which costs more than encoding a small value does.
        let mut vec: Vec<u8> = Vec::with_capacity(encoded_len);
        // SAFETY: The same as `append_to_vec`.
        unsafe {
            append_to_vec_with_unchecked(
                &mut vec,
                || Ok(encoded_len),
                |_, t| Ok(self.encode_to_slice_unchecked(t)),
            )?;
        }
        Ok(vec)
    }
}

impl<T: EncodeToSlice + ?Sized> EncodeToSlice for &T {
    unsafe fn encode_to_slice_unchecked(&self, target: &mut [MaybeUninit<u8>]) -> usize {
        // SAFETY: The caller ensures `target` has at least `encoded_len` bytes.
        unsafe { (**self).encode_to_slice_unchecked(target) }
    }

    fn encode_to_slice(&self, target: &mut [u8]) -> Result<usize, Error> {
        (**self).encode_to_slice(target)
    }

    #[cfg(feature = "alloc")]
    fn append_to_vec(&self, target: &mut Vec<u8>) -> Result<usize, Error> {
        (**self).append_to_vec(target)
    }

    #[cfg(feature = "alloc")]
    fn encode_as_vec(&self) -> Result<Vec<u8>, Error> {
        (**self).encode_as_vec()
    }
}
