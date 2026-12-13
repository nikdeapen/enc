pub use case::*;
#[cfg(feature = "std")]
pub use decode_reader::*;
pub use decoder::*;
#[cfg(feature = "std")]
pub use encode_writer::*;
pub use encoder::*;
#[cfg(feature = "alloc")]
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
#[cfg(feature = "alloc")]
mod incremental_decoder;
#[cfg(feature = "alloc")]
mod incremental_encoder;
#[cfg(feature = "alloc")]
mod string_encoder;
mod validated;
mod validator;

#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "base-45",
    feature = "base-58",
    feature = "base-62",
    feature = "base-64",
    feature = "base-85",
    feature = "bech32",
    feature = "hex",
    feature = "percent"
))]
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
