//! Base-45 encoded data.

pub use base_45::*;

mod base_45;

mod decode;
mod encode;
mod simd;
mod validate;

#[cfg(feature = "serde")]
pub mod serde;
