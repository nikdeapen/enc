//! Base-32 encoded data.

pub use alphabet::*;
pub use base_32::*;
pub use case::*;

mod alphabet;
mod base_32;
mod case;

mod decode;
mod encode;
mod simd;
mod validate;
