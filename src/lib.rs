#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(test), no_std)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

pub use case::*;
#[cfg(feature = "std")]
pub use decode_reader::*;
pub use decoder::*;
#[cfg(feature = "std")]
pub use encode_writer::*;
pub use encoder::*;
pub use error::*;
pub use incremental_decoder::*;
#[cfg(feature = "alloc")]
pub use incremental_encoder::*;
#[cfg(feature = "alloc")]
pub use string_encoder::*;
pub use validated::*;
pub use validator::*;

mod case;
#[cfg(feature = "std")]
mod decode_reader;
mod decoder;
#[cfg(feature = "std")]
mod encode_writer;
mod encoder;
mod error;
mod incremental_decoder;
#[cfg(feature = "alloc")]
mod incremental_encoder;
#[cfg(feature = "alloc")]
mod string_encoder;
mod validated;
mod validator;

mod util;

#[cfg(feature = "base-32")]
pub mod base_32;
#[cfg(feature = "base-36")]
pub mod base_36;
#[cfg(feature = "base-45")]
pub mod base_45;
#[cfg(feature = "base-58")]
pub mod base_58;
#[cfg(feature = "base-62")]
pub mod base_62;
#[cfg(feature = "base-64")]
pub mod base_64;
#[cfg(feature = "base-85")]
pub mod base_85;
#[cfg(feature = "bech32")]
pub mod bech32;
#[cfg(feature = "hex")]
pub mod hex;
#[cfg(feature = "percent")]
pub mod percent;
#[cfg(feature = "serde")]
pub mod serde;

#[cfg(feature = "dev")]
pub mod test;
