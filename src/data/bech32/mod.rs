//! Bech32 & bech32m encoded data, like Nostr keys, Cosmos addresses, Lightning invoices & segwit addresses.

pub use bech32::*;
pub use bech32_values::*;
pub use segwit::*;
pub use variant::*;

mod bech32;
mod bech32_values;
mod segwit;
mod variant;

mod checksum;
mod decode;
mod encode;
mod validate;
