use crate::Case;

/// The chars that Crockford's alphabet reads as other chars, in either case.
///
/// # Note
/// - It reads `I` and `L` as `1` and `O` as `0`.
pub(super) const CROCKFORD_ALIASES: [(u8, u8); 6] = [
    (b'I', 1),
    (b'i', 1),
    (b'L', 1),
    (b'l', 1),
    (b'O', 0),
    (b'o', 0),
];

/// The char that Crockford's alphabet skips. It splits data into readable parts.
pub(super) const CROCKFORD_HYPHEN: u8 = b'-';

/// The flag of a char that can be in valid unpadded data, in [Alphabet::char_flags].
pub(super) const VALID_FLAG: u8 = 1;

/// The flag of a canonical char in uppercase, in [Alphabet::char_flags].
pub(super) const UPPER_FLAG: u8 = 2;

/// The flag of a canonical char in lowercase, in [Alphabet::char_flags].
pub(super) const LOWER_FLAG: u8 = 4;

/// The flags of every char in Crockford's alphabet.
const CROCKFORD_FLAGS: [u8; 256] = char_flags(Alphabet::Crockford);

/// The flags of every char in the z-base-32 alphabet.
const Z_BASE_32_FLAGS: [u8; 256] = char_flags(Alphabet::ZBase32);

/// The common base-32 alphabets.
#[must_use]
#[non_exhaustive]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Alphabet {
    /// The standard alphabet from RFC 4648 with `A-Z` and `2-7`.
    Standard,

    /// The extended hex alphabet from RFC 4648 with `0-9` and `A-V`.
    ///
    /// # Note
    /// - Without padding, it keeps the sort order of the data.
    Hex,

    /// Crockford's alphabet with `0-9` and `A-Z` without `I`, `L`, `O` and `U`.
    ///
    /// # Note
    /// - Without padding, it keeps the sort order of the data.
    /// - Decoding and [Base32::is_valid](crate::base_32::Base32::is_valid) skip hyphens.
    /// - They also read `I` and `L` as `1` and `O` as `0`.
    Crockford,

    /// The alphabet of z-base-32.
    ///
    /// # Note
    /// - The most common values get the chars that are easier to read and write.
    ZBase32,
}

/// Creates the flags of every char in an alphabet.
///
/// # Note
/// - The Crockford aliases and hyphen are valid but not canonical.
const fn char_flags(alphabet: Alphabet) -> [u8; 256] {
    let mut flags: [u8; 256] = [0; 256];
    let mut i: usize = 0;
    while i < 32 {
        flags[alphabet.chars(Case::Upper)[i] as usize] |= VALID_FLAG | UPPER_FLAG;
        flags[alphabet.chars(Case::Lower)[i] as usize] |= VALID_FLAG | LOWER_FLAG;
        i += 1;
    }
    let mut i: usize = 0;
    while matches!(alphabet, Alphabet::Crockford) && i < CROCKFORD_ALIASES.len() {
        flags[CROCKFORD_ALIASES[i].0 as usize] |= VALID_FLAG;
        i += 1;
    }
    if matches!(alphabet, Alphabet::Crockford) {
        flags[CROCKFORD_HYPHEN as usize] |= VALID_FLAG;
    }
    flags
}

impl Alphabet {
    //! Chars

    /// Gets the 32 chars in a case, indexed by value.
    #[inline(always)]
    pub(super) const fn chars(&self, case: Case) -> &'static [u8; 32] {
        match (self, case) {
            (Self::Standard, Case::Upper) => b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567",
            (Self::Standard, Case::Lower) => b"abcdefghijklmnopqrstuvwxyz234567",
            (Self::Hex, Case::Upper) => b"0123456789ABCDEFGHIJKLMNOPQRSTUV",
            (Self::Hex, Case::Lower) => b"0123456789abcdefghijklmnopqrstuv",
            (Self::Crockford, Case::Upper) => b"0123456789ABCDEFGHJKMNPQRSTVWXYZ",
            (Self::Crockford, Case::Lower) => b"0123456789abcdefghjkmnpqrstvwxyz",
            (Self::ZBase32, Case::Upper) => b"YBNDRFG8EJKMCPQXOT1UWISZA345H769",
            (Self::ZBase32, Case::Lower) => b"ybndrfg8ejkmcpqxot1uwisza345h769",
        }
    }

    /// Gets the flags of every char.
    ///
    /// # Note
    /// - The flags are `VALID_FLAG`, `UPPER_FLAG` and `LOWER_FLAG`.
    /// - Only Crockford's alphabet and z-base-32 have flags. Their chars are not 2 runs.
    /// - The others are checked with their runs.
    #[inline(always)]
    pub(super) const fn char_flags(&self) -> &'static [u8; 256] {
        match self {
            Self::Crockford => &CROCKFORD_FLAGS,
            Self::ZBase32 => &Z_BASE_32_FLAGS,
            Self::Standard | Self::Hex => &[0; 256],
        }
    }

    /// Checks if the chars are coded with lookups.
    ///
    /// # Note
    /// - It's true for Crockford's alphabet and z-base-32. Their chars are not 2 runs of the ASCII
    ///   table in each case.
    /// - The chars of the others are 2 runs. So they can be coded by adding a shift for each run.
    #[inline(always)]
    pub(super) const fn is_lookup(&self) -> bool {
        matches!(self, Self::Crockford | Self::ZBase32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_unique_alphanumeric_chars_in_each_case() {
        for alphabet in [
            Alphabet::Standard,
            Alphabet::Hex,
            Alphabet::Crockford,
            Alphabet::ZBase32,
        ] {
            let upper: &[u8; 32] = alphabet.chars(Case::Upper);
            let lower: &[u8; 32] = alphabet.chars(Case::Lower);
            for (i, c) in upper.iter().enumerate() {
                assert!(
                    c.is_ascii_alphanumeric(),
                    "alphabet={alphabet:?} c={c:#04X}"
                );
                assert_eq!(
                    c.to_ascii_lowercase(),
                    lower[i],
                    "alphabet={alphabet:?} c={c:#04X}"
                );
                assert!(!upper[..i].contains(c), "alphabet={alphabet:?} c={c:#04X}");
                assert!(!c.is_ascii_lowercase(), "alphabet={alphabet:?} c={c:#04X}");
            }
        }
    }
}
