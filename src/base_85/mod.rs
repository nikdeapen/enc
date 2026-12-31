//! Base-85 encoded data.

pub use base_85::*;
pub use variant::*;

mod base_85;
mod variant;

#[cfg(test)]
use test_ascii85::*;

#[cfg(test)]
mod test_ascii85;

mod ascii85;
mod decode;
mod encode;
mod simd;
mod validate;
