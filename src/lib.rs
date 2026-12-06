#![doc = include_str!("../README.md")]
#![cfg_attr(not(test), no_std)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "data")]
pub use data::*;
pub use error::*;
#[cfg(feature = "std")]
pub use util::*;
#[cfg(feature = "value")]
pub use value::*;

#[cfg(feature = "data")]
mod data;
mod error;
mod util;
#[cfg(feature = "value")]
mod value;

#[cfg(feature = "dev")]
pub mod test;
