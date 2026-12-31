//! Bech32 and bech32m encoded data.
//!
//! # Note
//! - It is used by Nostr keys, Cosmos addresses, Lightning invoices and segwit addresses.

pub use bech32::*;
pub use bech32_values::*;
pub use hrp_of::*;
pub use segwit::*;
pub use variant::*;

mod bech32;
mod bech32_values;
mod hrp_of;
mod segwit;
mod variant;

mod checksum;
mod decode;
mod encode;
mod validate;
