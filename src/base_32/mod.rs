//! Base-32 encoded data.

pub use alphabet::*;
pub use base_32::*;

mod alphabet;
mod base_32;

mod decode;
mod encode;
mod simd;
mod validate;

#[cfg(feature = "serde")]
pub mod serde;
