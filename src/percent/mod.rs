//! URL percent encoded data.

pub use percent::*;
pub use special_set::*;

mod percent;
mod special_set;

mod decode;
mod encode;
mod simd;
mod validate;

#[cfg(feature = "serde")]
pub mod serde;
