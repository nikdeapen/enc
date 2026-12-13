use crate::var_int::impl_var_int::{VarInt16, VarInt32, VarInt64, VarInt128, VarIntSize};
use crate::{DecodeFromSlice, Error};

macro_rules! impl_var_int_decode {
    ($target_type:ident, $unsigned_type:ty) => {
        impl $target_type {
            //! Decoding

            /// Decodes the var-int that starts with the `first` byte, with the `next` bytes after it.
            ///
            /// # Errors
            /// - `InvalidEncodedData` if the var-int is too big for its type, at the index of its last byte.
            /// - `InvalidEncodedData` if the var-int ends with a zero byte after its first, which only a longer encoding of a smaller value has.
            /// - Any error of `next`.
            #[inline(always)]
            fn decode_bytes<F>(first: u8, mut next: F) -> Result<Self, Error>
            where
                F: FnMut() -> Result<u8, Error>,
            {
                let mut value: $unsigned_type = (first & 0x7F) as $unsigned_type;
                if first & 0x80 == 0 {
                    return Ok(Self::from(value));
                }
                let mut shift: u32 = 7;
                for index in 1..(Self::MAX_ENCODED_LEN - 1) {
                    let b: u8 = next()?;
                    value |= ((b & 0x7F) as $unsigned_type) << shift;
                    if b & 0x80 == 0 {
                        return match b {
                            0 => Err(zero_byte_error(index)),
                            _ => Ok(Self::from(value)),
                        };
                    }
                    shift += 7;
                }
                let b: u8 = next()?;
                let index: usize = Self::MAX_ENCODED_LEN - 1;
                match b {
                    0 => Err(zero_byte_error(index)),
                    _ if b & Self::LAST_BYTE_MASK == 0 => {
                        Ok(Self::from(value | ((b as $unsigned_type) << shift)))
                    }
                    _ => Err(too_big_error(
                        index,
                        concat!("the var-int is too big for ", stringify!($unsigned_type)),
                    )),
                }
            }
        }

        impl DecodeFromSlice for $target_type {
            fn decode_from_slice(data: &[u8]) -> Result<Self, Error> {
                let mut bytes: core::slice::Iter<'_, u8> = data.iter();
                let value: Self = {
                    let mut next = || bytes.next().copied().ok_or_else(|| ended_error(data.len()));
                    let first: u8 = next()?;
                    Self::decode_bytes(first, next)?
                };
                match bytes.as_slice().len() {
                    0 => Ok(value),
                    rest => Err(extra_bytes_error(data.len() - rest)),
                }
            }
        }

        #[cfg(feature = "std")]
        impl $crate::DecodeFromReadPrefix for $target_type {
            fn decode_from_read_prefix_with_first_byte<R>(
                r: &mut R,
                first: u8,
            ) -> Result<Self, Error>
            where
                R: std::io::Read + ?Sized,
            {
                Self::decode_bytes(first, || Ok($crate::util::read_single_byte(r)?))
            }
        }

        #[cfg(feature = "std")]
        $crate::value::impl_decode_from_read_by_prefix!($target_type);

        #[cfg(feature = "tokio")]
        impl $target_type {
            /// Decodes a var-int from the `AsyncRead`, given its `first` byte.
            ///
            /// # Errors
            /// - `InvalidEncodedData` if the var-int is invalid, like `decode_from_slice`.
            /// - `Stream` if the `AsyncRead` fails, or ends before the var-int does.
            pub(crate) async fn decode_from_async_read_with_first_byte<R>(
                r: &mut R,
                first: u8,
            ) -> Result<Self, Error>
            where
                R: ::tokio::io::AsyncRead + Unpin + Send + ?Sized,
            {
                use ::tokio::io::AsyncReadExt;
                use $crate::DecodeFromSlice;

                let mut buffer: [u8; Self::MAX_ENCODED_LEN] = [0; Self::MAX_ENCODED_LEN];
                buffer[0] = first;
                let mut len: usize = 1;
                while buffer[len - 1] & 0x80 != 0 && len < Self::MAX_ENCODED_LEN {
                    buffer[len] = r.read_u8().await?;
                    len += 1;
                }
                Self::decode_from_slice(&buffer[..len])
            }
        }

        #[cfg(feature = "tokio")]
        impl $crate::DecodeFromAsyncRead for $target_type {
            async fn decode_from_async_read<R>(r: &mut R) -> Result<Self, Error>
            where
                R: ::tokio::io::AsyncRead + Unpin + Send + ?Sized,
            {
                use ::tokio::io::AsyncReadExt;

                let first: u8 = r.read_u8().await?;
                Self::decode_from_async_read_with_first_byte(r, first).await
            }
        }
    };
}

// The errors are built inline, since a call to build one gives the decoder a stack frame that every call pays for.

/// Creates the error for a var-int with a zero byte at the `index` after its first, which only a longer encoding of a smaller value has.
#[inline(always)]
fn zero_byte_error(index: usize) -> Error {
    Error::invalid_encoded_data_at(index, "the var-int ends with a zero byte")
}

/// Creates the error for a var-int with a last byte at the `index` that is too big for its type, with the `message` that names the type.
#[inline(always)]
fn too_big_error(index: usize, message: &'static str) -> Error {
    Error::invalid_encoded_data_at(index, message)
}

/// Creates the error for data that ends at the `index` before its var-int does.
#[inline(always)]
fn ended_error(index: usize) -> Error {
    Error::invalid_encoded_data_at(index, "the data ends before the var-int does")
}

/// Creates the error for data with bytes from the `index` after its var-int.
#[inline(always)]
fn extra_bytes_error(index: usize) -> Error {
    Error::invalid_encoded_data_at(index, "the data has bytes after the var-int")
}

impl_var_int_decode!(VarInt16, u16);
impl_var_int_decode!(VarInt32, u32);
impl_var_int_decode!(VarInt64, u64);
impl_var_int_decode!(VarInt128, u128);
impl_var_int_decode!(VarIntSize, usize);

#[cfg(test)]
#[cfg(feature = "dev")]
mod tests {
    use crate::test::hex;
    #[cfg(feature = "tokio")]
    use crate::util::block_on;
    use crate::var_int::{VarInt16, VarInt32, VarInt64, VarInt128, VarIntSize};
    #[cfg(feature = "tokio")]
    use crate::{DecodeFromAsyncRead, DecodeFromRead};
    use crate::{DecodeFromReadPrefix, DecodeFromSlice, Error};
    use std::io::Cursor;

    /// Decodes the `encoded` var-int from a slice, where any error is `InvalidEncodedData`.
    fn decode_from_slice<T: DecodeFromSlice>(encoded: &[u8]) -> Option<T> {
        match T::decode_from_slice(encoded) {
            Ok(value) => Some(value),
            Err(error) => {
                let is_invalid: bool = matches!(error, Error::InvalidEncodedData { .. });
                assert!(is_invalid, "encoded={} error={error}", hex(encoded));
                None
            }
        }
    }

    /// Checks each of the `test_cases` fails to decode from a `Read` prefix as the var-int type `T`.
    fn check_invalid<T: DecodeFromReadPrefix>(test_cases: &[&[u8]]) {
        for encoded in test_cases {
            let result: Result<T, Error> = T::decode_from_read_prefix(&mut Cursor::new(encoded));
            let is_invalid: bool = matches!(result, Err(Error::InvalidEncodedData { .. }));
            assert!(is_invalid, "encoded={}", hex(encoded));
        }
    }

    #[test]
    fn invalid_reasons() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", "at index 0: the data ends before the var-int does"),
            (b"\x80", "at index 1: the data ends before the var-int does"),
            (b"\x80\x00", "at index 1: the var-int ends with a zero byte"),
            (
                b"\xFF\xFF\xFF\xFF\x00",
                "at index 4: the var-int ends with a zero byte",
            ),
            (
                b"\xFF\xFF\xFF\xFF\x10",
                "at index 4: the var-int is too big for u32",
            ),
            (
                b"\x01\x02",
                "at index 1: the data has bytes after the var-int",
            ),
        ];
        for (encoded, reason) in test_cases {
            let result: Result<VarInt32, Error> = VarInt32::decode_from_slice(encoded);
            let expected: String = format!("invalid encoded data {reason}");
            let result: Result<VarInt32, String> = result.map_err(|e| e.to_string());
            assert_eq!(result, Err(expected), "encoded={}", hex(encoded));
        }

        let result: Result<VarInt16, Error> = VarInt16::decode_from_slice(b"\xFF\xFF\x04");
        let expected: &str = "invalid encoded data at index 2: the var-int is too big for u16";
        assert_eq!(result.map_err(|e| e.to_string()), Err(expected.to_string()));
    }

    #[test]
    fn var_int_16_overflow() {
        // The last byte holds only bits 0 & 1.
        check_invalid::<VarInt16>(&[b"\xFF\xFF\x04", b"\xFF\xFF\xFF"]);
    }

    #[test]
    fn var_int_32_overflow() {
        // The last byte holds only bits 0 to 3.
        check_invalid::<VarInt32>(&[b"\xFF\xFF\xFF\xFF\x10", b"\xFF\xFF\xFF\xFF\xFF"]);
    }

    #[test]
    fn var_int_64_overflow() {
        // The last byte holds only bit 0.
        check_invalid::<VarInt64>(&[
            b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x02",
            b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF",
        ]);
    }

    #[test]
    fn var_int_128_overflow() {
        // The last byte holds only bits 0 & 1.
        let too_big: Vec<u8> = [[0xFF; 18].as_slice(), &[0x04]].concat();
        let too_long: Vec<u8> = [0xFF; 19].to_vec();
        check_invalid::<VarInt128>(&[&too_big, &too_long]);
    }

    #[test]
    fn var_int_size_overflow() {
        // The last byte holds only bits 0 to 3 on 32 bits, & only bit 0 on 64 bits.
        #[cfg(target_pointer_width = "32")]
        check_invalid::<VarIntSize>(&[b"\xFF\xFF\xFF\xFF\x10", b"\xFF\xFF\xFF\xFF\xFF"]);
        #[cfg(target_pointer_width = "64")]
        check_invalid::<VarIntSize>(&[
            b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x02",
            b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF",
        ]);
    }

    #[test]
    fn overlong() {
        check_invalid::<VarInt16>(&[b"\x80\x00", b"\x81\x80\x00", b"\xFF\xFF\x00"]);
    }

    #[test]
    fn var_int_16_decode_from_slice() {
        let test_cases: &[(&[u8], Option<u16>)] = &[
            (b"\x00", Some(0x00)),
            (b"\x80\x01", Some(0x80)),
            (b"\xFF\xFF\x03", Some(u16::MAX)),
            (b"", None),                 // empty
            (b"\x80", None),             // truncated
            (b"\x80\x00", None),         // overlong
            (b"\x81\x80\x00", None),     // overlong
            (b"\x00\x00", None),         // trailing byte
            (b"\xFF\xFF\x03\x00", None), // trailing byte
            (b"\xFF\xFF\x04", None),     // overflow
        ];

        for (encoded, expected) in test_cases {
            let result: Option<u16> = decode_from_slice::<VarInt16>(encoded).map(VarInt16::value);
            assert_eq!(result, *expected, "encoded={}", hex(encoded));
        }
    }

    #[test]
    fn var_int_32_decode_from_slice() {
        let test_cases: &[(&[u8], Option<u32>)] = &[
            (b"\x00", Some(0x00)),
            (b"\x80\x01", Some(0x80)),
            (b"\xFF\xFF\xFF\xFF\x0F", Some(u32::MAX)),
            (b"", None),                         // empty
            (b"\x80", None),                     // truncated
            (b"\x80\x00", None),                 // overlong
            (b"\x81\x80\x00", None),             // overlong
            (b"\x00\x00", None),                 // trailing byte
            (b"\xFF\xFF\xFF\xFF\x0F\x00", None), // trailing byte
            (b"\xFF\xFF\xFF\xFF\x10", None),     // overflow
        ];

        for (encoded, expected) in test_cases {
            let result: Option<u32> = decode_from_slice::<VarInt32>(encoded).map(VarInt32::value);
            assert_eq!(result, *expected, "encoded={}", hex(encoded));
        }
    }

    #[test]
    fn var_int_64_decode_from_slice() {
        let test_cases: &[(&[u8], Option<u64>)] = &[
            (b"\x00", Some(0x00)),
            (b"\x80\x01", Some(0x80)),
            (b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x01", Some(u64::MAX)),
            (b"", None),                                             // empty
            (b"\x80", None),                                         // truncated
            (b"\x80\x00", None),                                     // overlong
            (b"\x81\x80\x00", None),                                 // overlong
            (b"\x00\x00", None),                                     // trailing byte
            (b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x01\x00", None), // trailing byte
            (b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x02", None),     // overflow
        ];

        for (encoded, expected) in test_cases {
            let result: Option<u64> = decode_from_slice::<VarInt64>(encoded).map(VarInt64::value);
            assert_eq!(result, *expected, "encoded={}", hex(encoded));
        }
    }

    #[test]
    fn var_int_128_decode_from_slice() {
        let test_cases: &[(&[u8], Option<u128>)] = &[
            (b"\x00", Some(0x00)),
            (b"\x80\x01", Some(0x80)),
            (
                b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x03",
                Some(u128::MAX),
            ),
            (b"", None),             // empty
            (b"\x80", None),         // truncated
            (b"\x80\x00", None),     // overlong
            (b"\x81\x80\x00", None), // overlong
            (b"\x00\x00", None),     // trailing byte
            (
                b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x03\x00",
                None,
            ), // trailing byte
            (
                b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x04",
                None,
            ), // overflow
        ];

        for (encoded, expected) in test_cases {
            let result: Option<u128> =
                decode_from_slice::<VarInt128>(encoded).map(VarInt128::value);
            assert_eq!(result, *expected, "encoded={}", hex(encoded));
        }
    }

    #[test]
    fn var_int_size_decode_from_slice() {
        let test_cases: &[(&[u8], Option<usize>)] = &[
            (b"\x00", Some(0x00)),
            (b"\x80\x01", Some(0x80)),
            #[cfg(target_pointer_width = "32")]
            (b"\xFF\xFF\xFF\xFF\x0F", Some(usize::MAX)),
            #[cfg(target_pointer_width = "64")]
            (
                b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x01",
                Some(usize::MAX),
            ),
            (b"", None),             // empty
            (b"\x80", None),         // truncated
            (b"\x80\x00", None),     // overlong
            (b"\x81\x80\x00", None), // overlong
            (b"\x00\x00", None),     // trailing byte
            #[cfg(target_pointer_width = "32")]
            (b"\xFF\xFF\xFF\xFF\x0F\x00", None), // trailing byte
            #[cfg(target_pointer_width = "64")]
            (b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x01\x00", None), // trailing byte
            #[cfg(target_pointer_width = "32")]
            (b"\xFF\xFF\xFF\xFF\x10", None), // overflow
            #[cfg(target_pointer_width = "64")]
            (b"\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x02", None), // overflow
        ];

        for (encoded, expected) in test_cases {
            let result: Option<usize> =
                decode_from_slice::<VarIntSize>(encoded).map(VarIntSize::value);
            assert_eq!(result, *expected, "encoded={}", hex(encoded));
        }
    }

    #[test]
    #[cfg(feature = "tokio")]
    fn decode_from_async_read() {
        let test_cases: &[&[u8]] = &[
            b"",
            b"\x00",
            b"\x7F\x01",
            b"\xAC\x02",
            b"\x80",
            b"\x80\x00",
            b"\xFF\xFF\xFF\xFF\x0F",
            b"\xFF\xFF\xFF\xFF\x10",
            b"\xFF\xFF\xFF\xFF\xFF\x01",
        ];
        for data in test_cases {
            let (mut sync_r, mut async_r): (&[u8], &[u8]) = (data, data);
            let expected: Result<VarInt32, String> =
                VarInt32::decode_from_read(&mut sync_r).map_err(|e| e.to_string());
            let result: Result<VarInt32, String> =
                block_on(VarInt32::decode_from_async_read(&mut async_r)).map_err(|e| e.to_string());
            assert_eq!(result, expected, "data={}", hex(data));
            assert_eq!(async_r, sync_r, "data={}", hex(data));
        }
    }
}
