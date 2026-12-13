//! Hexadecimal encoded data.

pub use hex::*;

mod hex;

mod decode;
mod encode;
mod simd;

#[cfg(feature = "serde")]
pub mod serde;
