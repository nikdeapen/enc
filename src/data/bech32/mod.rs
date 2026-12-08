//! Bech32 & bech32m encoded data, like Nostr keys & Cosmos addresses.

pub use bech32::*;
pub use variant::*;

mod bech32;
mod variant;

mod checksum;
mod decode;
mod encode;
mod validate;
