use core::fmt::{Display, Formatter};

macro_rules! impl_var_int {
    ($target_type:ident, $unsigned_type:ty, $signed_type:ty, $bit_size:expr) => {
        #[doc = concat!("A variable-length encoded `", stringify!($unsigned_type), "` value.")]
        ///
        /// # Note
        /// - Each value has one encoding, so decoding rejects a longer encoding of a smaller value.
        ///
        /// # Examples
        /// ```
        #[doc = concat!("use enc::var_int::", stringify!($target_type), ";")]
        /// use enc::{DecodeFromSlice, EncodeToSlice};
        ///
        #[doc = concat!("let value: ", stringify!($target_type), " = ", stringify!($target_type), "::from(300", stringify!($unsigned_type), ");")]
        /// let encoded: Vec<u8> = value.encode_as_vec()?;
        /// assert_eq!(encoded, b"\xAC\x02");
        #[doc = concat!("assert_eq!(", stringify!($target_type), "::decode_from_slice(&encoded)?, value);")]
        ///
        /// // A signed value is zigzag encoded, so small negative values are short.
        #[doc = concat!("let negative: ", stringify!($target_type), " = ", stringify!($target_type), "::from_zigzag(-2);")]
        /// assert_eq!(negative.encode_as_vec()?, b"\x03");
        /// assert_eq!(negative.to_zigzag(), -2);
        /// # Ok::<(), enc::Error>(())
        /// ```
        #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
        pub struct $target_type {
            pub(in crate::var_int) value: $unsigned_type,
        }

        impl $target_type {
            //! Construction

            #[doc = concat!("Creates a `", stringify!($target_type), "` from the `", stringify!($unsigned_type), "` value.")]
            #[must_use]
            pub const fn new(value: $unsigned_type) -> Self {
                Self { value }
            }
        }

        impl From<$unsigned_type> for $target_type {
            fn from(value: $unsigned_type) -> Self {
                Self::new(value)
            }
        }

        impl From<&$unsigned_type> for $target_type {
            fn from(value: &$unsigned_type) -> Self {
                Self::new(*value)
            }
        }

        impl From<$target_type> for $unsigned_type {
            fn from(value: $target_type) -> Self {
                value.value
            }
        }

        impl $target_type {
            //! Constants

            #[doc = concat!("The maximum length of a var-int encoded `", stringify!($unsigned_type), "` value.")]
            pub const MAX_ENCODED_LEN: usize = $bit_size.div_ceil(7) as usize;

            /// The last decoded byte mask. (used to detect integer overflow while decoding)
            pub(in crate::value::var_int) const LAST_BYTE_MASK: u8 = 0xFF << ($bit_size % 7);
        }

        impl $target_type {
            //! Properties

            /// Gets the value.
            #[must_use]
            pub const fn value(self) -> $unsigned_type {
                self.value
            }
        }

        impl $target_type {
            //! Zigzag

            #[doc = concat!("Creates a `", stringify!($target_type), "` from the `", stringify!($signed_type), "` value using zigzag encoding.")]
            #[must_use]
            pub const fn from_zigzag(value: $signed_type) -> Self {
                Self {
                    value: (value.wrapping_shl(1) ^ (value >> ($bit_size - 1))) as $unsigned_type,
                }
            }

            #[doc = concat!("Converts the `", stringify!($target_type), "` to an `", stringify!($signed_type), "` value using zigzag encoding.")]
            #[must_use]
            pub const fn to_zigzag(self) -> $signed_type {
                ((self.value >> 1) as $signed_type) ^ (-((self.value & 1) as $signed_type))
            }
        }

        impl Display for $target_type {
            fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}", self.value)
            }
        }

        #[cfg(feature = "serde")]
        impl ::serde::Serialize for $target_type {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: ::serde::Serializer,
            {
                ::serde::Serialize::serialize(&self.value, serializer)
            }
        }

        #[cfg(feature = "serde")]
        impl<'de> ::serde::Deserialize<'de> for $target_type {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                <$unsigned_type as ::serde::Deserialize>::deserialize(deserializer).map(Self::from)
            }
        }
    };
}

impl_var_int!(VarInt16, u16, i16, u16::BITS);
impl_var_int!(VarInt32, u32, i32, u32::BITS);
impl_var_int!(VarInt64, u64, i64, u64::BITS);
impl_var_int!(VarInt128, u128, i128, u128::BITS);
impl_var_int!(VarIntSize, usize, isize, usize::BITS);

#[cfg(test)]
#[cfg(feature = "dev")]
mod tests {
    use crate::EncodedLen;
    use crate::var_int::{VarInt16, VarInt32, VarInt64, VarInt128, VarIntSize};
    use std::error::Error;

    #[test]
    fn max_encoded_len() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            VarInt16::MAX_ENCODED_LEN,
            VarInt16::from(u16::MAX).encoded_len()?
        );
        assert_eq!(
            VarInt32::MAX_ENCODED_LEN,
            VarInt32::from(u32::MAX).encoded_len()?
        );
        assert_eq!(
            VarInt64::MAX_ENCODED_LEN,
            VarInt64::from(u64::MAX).encoded_len()?
        );
        assert_eq!(
            VarInt128::MAX_ENCODED_LEN,
            VarInt128::from(u128::MAX).encoded_len()?
        );
        assert_eq!(
            VarIntSize::MAX_ENCODED_LEN,
            VarIntSize::from(usize::MAX).encoded_len()?
        );
        Ok(())
    }

    #[test]
    fn from_zigzag() {
        let test_cases: &[(i32, u32)] = &[
            (0, 0),
            (-1, 1),
            (1, 2),
            (-2, 3),
            (2, 4),
            (-3, 5),
            (3, 6),
            (-4, 7),
            (4, 8),
            (-5, 9),
            (5, 10),
        ];

        for (value, expected) in test_cases {
            let result: u32 = VarInt32::from_zigzag(*value).value;
            assert_eq!(result, *expected, "value={value}");
        }
    }

    #[test]
    fn to_zigzag() {
        for i in -100i32..100i32 {
            let result: i16 = VarInt16::from_zigzag(i as i16).to_zigzag();
            assert_eq!(result, i as i16, "value={i}");

            let result: i32 = VarInt32::from_zigzag(i).to_zigzag();
            assert_eq!(result, i, "value={i}");

            let result: i64 = VarInt64::from_zigzag(i as i64).to_zigzag();
            assert_eq!(result, i as i64, "value={i}");

            let result: i128 = VarInt128::from_zigzag(i as i128).to_zigzag();
            assert_eq!(result, i as i128, "value={i}");

            let result: isize = VarIntSize::from_zigzag(i as isize).to_zigzag();
            assert_eq!(result, i as isize, "value={i}");
        }
    }

    #[test]
    fn zigzag_max() {
        let result: i16 = VarInt16::from_zigzag(i16::MAX).to_zigzag();
        assert_eq!(result, i16::MAX);

        let result: i32 = VarInt32::from_zigzag(i32::MAX).to_zigzag();
        assert_eq!(result, i32::MAX);

        let result: i64 = VarInt64::from_zigzag(i64::MAX).to_zigzag();
        assert_eq!(result, i64::MAX);

        let result: i128 = VarInt128::from_zigzag(i128::MAX).to_zigzag();
        assert_eq!(result, i128::MAX);

        let result: isize = VarIntSize::from_zigzag(isize::MAX).to_zigzag();
        assert_eq!(result, isize::MAX);
    }

    #[test]
    fn zigzag_min() {
        let result: i16 = VarInt16::from_zigzag(i16::MIN).to_zigzag();
        assert_eq!(result, i16::MIN);

        let result: i32 = VarInt32::from_zigzag(i32::MIN).to_zigzag();
        assert_eq!(result, i32::MIN);

        let result: i64 = VarInt64::from_zigzag(i64::MIN).to_zigzag();
        assert_eq!(result, i64::MIN);

        let result: i128 = VarInt128::from_zigzag(i128::MIN).to_zigzag();
        assert_eq!(result, i128::MIN);

        let result: isize = VarIntSize::from_zigzag(isize::MIN).to_zigzag();
        assert_eq!(result, isize::MIN);
    }

    #[test]
    #[cfg(feature = "serde")]
    fn serde() {
        use serde_test::{Token, assert_tokens};

        assert_tokens(&VarInt16::from(300u16), &[Token::U16(300)]);
        assert_tokens(&VarInt32::from(u32::MAX), &[Token::U32(u32::MAX)]);
        assert_tokens(&VarInt64::from(1u64 << 40), &[Token::U64(1 << 40)]);
        assert_tokens(&VarIntSize::from(7usize), &[Token::U64(7)]);
    }

    #[test]
    fn construction_and_references() {
        use crate::{DecodeFromRead, EncodeToSlice, EncodeToWrite};
        use std::io::{Read, Write};

        const VALUE: VarInt32 = VarInt32::new(300);
        assert_eq!(VarInt32::default(), VarInt32::new(0));
        assert_eq!(u32::from(VALUE), 300);

        let r: &VarInt32 = &VALUE;
        assert_eq!(r.encoded_len().unwrap(), 2);
        assert_eq!(r.encode_as_vec().unwrap(), b"\xAC\x02");

        let mut encoded: Vec<u8> = Vec::default();
        let w: &mut dyn Write = &mut encoded;
        assert_eq!(r.encode_to_write(w).unwrap(), 2);
        assert_eq!(encoded, b"\xAC\x02");

        let mut slice: &[u8] = &encoded;
        let reader: &mut dyn Read = &mut slice;
        assert_eq!(VarInt32::decode_from_read(reader).unwrap(), VALUE);
    }
}
