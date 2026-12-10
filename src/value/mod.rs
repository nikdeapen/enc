#[cfg(feature = "tokio")]
pub use decode_from_async_read::*;
#[cfg(all(feature = "tokio", feature = "var-int"))]
pub use decode_from_async_read_length_prefixed::*;
#[cfg(feature = "std")]
pub use decode_from_read::*;
#[cfg(all(feature = "std", feature = "var-int"))]
pub use decode_from_read_length_prefixed::*;
#[cfg(feature = "std")]
pub use decode_from_read_prefix::*;
pub use decode_from_slice::*;
pub use decode_from_slice_borrowed::*;
#[cfg(feature = "tokio")]
pub use encode_to_async_write::*;
#[cfg(all(feature = "tokio", feature = "var-int"))]
pub use encode_to_async_write_length_prefixed::*;
pub use encode_to_slice::*;
#[cfg(feature = "std")]
pub use encode_to_write::*;
#[cfg(all(feature = "std", feature = "var-int"))]
pub use encode_to_write_length_prefixed::*;
pub use encoded_len::*;

#[cfg(feature = "tokio")]
mod decode_from_async_read;
#[cfg(all(feature = "tokio", feature = "var-int"))]
mod decode_from_async_read_length_prefixed;
#[cfg(feature = "std")]
mod decode_from_read;
#[cfg(all(feature = "std", feature = "var-int"))]
mod decode_from_read_length_prefixed;
#[cfg(feature = "std")]
mod decode_from_read_prefix;
mod decode_from_slice;
mod decode_from_slice_borrowed;
#[cfg(feature = "tokio")]
mod encode_to_async_write;
#[cfg(all(feature = "tokio", feature = "var-int"))]
mod encode_to_async_write_length_prefixed;
mod encode_to_slice;
#[cfg(feature = "std")]
mod encode_to_write;
#[cfg(all(feature = "std", feature = "var-int"))]
mod encode_to_write_length_prefixed;
mod encoded_len;

#[cfg(all(feature = "std", feature = "var-int"))]
pub(crate) use macros::*;

#[cfg(all(feature = "std", feature = "var-int"))]
mod macros;

#[cfg(feature = "var-int")]
pub mod var_int;
