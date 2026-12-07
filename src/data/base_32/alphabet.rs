use crate::base_32::Case;

/// The base-32 alphabets from RFC 4648.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Alphabet {
    /// The standard alphabet: `A-Z` & `2-7`.
    Standard,

    /// The extended hex alphabet: `0-9` & `A-V`, which keeps the sort order of the data.
    Hex,
}

impl Alphabet {
    //! Chars

    /// Gets the 32 chars in the `case`, indexed by value.
    #[inline(always)]
    pub(crate) const fn chars(&self, case: Case) -> &'static [u8; 32] {
        match (self, case) {
            (Self::Standard, Case::Upper) => b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567",
            (Self::Standard, Case::Lower) => b"abcdefghijklmnopqrstuvwxyz234567",
            (Self::Hex, Case::Upper) => b"0123456789ABCDEFGHIJKLMNOPQRSTUV",
            (Self::Hex, Case::Lower) => b"0123456789abcdefghijklmnopqrstuv",
        }
    }
}
