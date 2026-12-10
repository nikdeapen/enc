//! Base-64 encoded data.

pub use base_64::*;

mod base_64;

mod decode;
mod encode;
mod simd;
mod validate;

#[cfg(feature = "serde")]
pub mod serde;
