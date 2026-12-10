//! Bech32 & bech32m encoded data, like Nostr keys, Cosmos addresses & Lightning invoices.

pub use bech32::*;
pub use bech32_values::*;
pub use variant::*;

mod bech32;
mod bech32_values;
mod variant;

mod checksum;
mod decode;
mod encode;
mod validate;
