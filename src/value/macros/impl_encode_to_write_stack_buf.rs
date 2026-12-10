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
                W: std::io::Write,
            {
                use $crate::EncodeToSlice;

                let mut buffer: [u8; $max_encoded_len] = [0u8; $max_encoded_len];
                let encoded_len: usize = unsafe { self.encode_to_slice_unchecked(&mut buffer) };
                w.write_all(&buffer[..encoded_len])?;
                Ok(encoded_len)
            }
        }
    };
}

pub(crate) use impl_encode_to_write_stack_buf;
