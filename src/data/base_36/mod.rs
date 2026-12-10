//! Base-36 encoded data.

pub use base_36::*;

mod base_36;

mod values;

#[cfg(feature = "serde")]
pub mod serde;
