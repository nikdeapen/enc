//! Base-62 encoded data.

pub use alphabet::*;
pub use base_62::*;

mod alphabet;
mod base_62;

#[cfg(feature = "serde")]
pub mod serde;
