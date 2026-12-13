/// Implements the `EncodeToWrite` trait for the `target_type`, through a stack buffer of the `max_encoded_len`.
///
/// # Note
/// - The `target_type` also implements `EncodeToSlice`, which encodes the value to the buffer before it goes to the `Write`.
///
/// # Safety
/// - The `max_encoded_len` is at least the `encoded_len` of every value, or the impl writes past the end of the buffer.
macro_rules! impl_encode_to_write_stack_buf {
    ($target_type:ty, $max_encoded_len:expr) => {
        impl $crate::EncodeToWrite for $target_type {
            fn encode_to_write<W>(&self, w: &mut W) -> Result<usize, $crate::Error>
            where
                W: std::io::Write + ?Sized,
            {
                use core::mem::MaybeUninit;
                use $crate::EncodeToSlice;

                let mut buffer: [MaybeUninit<u8>; $max_encoded_len] =
                    [MaybeUninit::uninit(); $max_encoded_len];
                // SAFETY: The buffer is as long as the longest encoding of the type.
                let encoded_len: usize = unsafe { self.encode_to_slice_unchecked(&mut buffer) };
                // SAFETY: `encode_to_slice_unchecked` initialized the first `encoded_len` bytes.
                let bytes: &[u8] =
                    unsafe { $crate::util::assume_init_slice(&buffer[..encoded_len]) };
                w.write_all(bytes)?;
                Ok(encoded_len)
            }
        }
    };
}

pub(crate) use impl_encode_to_write_stack_buf;
