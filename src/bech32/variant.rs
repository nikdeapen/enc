/// A variant of bech32.
///
/// # Note
/// - The variants differ only in the constant of their checksums.
#[must_use]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Variant {
    /// The bech32 of BIP-173. Nostr keys and segwit version 0 addresses use it.
    Bech32,

    /// The bech32m of BIP-350. It fixes a weakness of the bech32 checksum.
    Bech32m,
}

impl Variant {
    //! Properties

    /// Gets the constant that the checksum of valid data leaves.
    #[inline(always)]
    pub(super) const fn constant(&self) -> u32 {
        match self {
            Self::Bech32 => 1,
            Self::Bech32m => 0x2BC8_30A3,
        }
    }
}
