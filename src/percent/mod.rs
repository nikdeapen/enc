//! URL percent encoded data.

pub use percent::*;
pub use special_set::*;
pub use special_set_iter::*;

mod percent;
mod special_set;
mod special_set_iter;

mod decode;
mod encode;
mod simd;
mod validate;

#[cfg(feature = "serde")]
pub mod serde;
