/// The common base-58 alphabets, which all leave out the chars that look alike.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Alphabet {
    /// The Bitcoin alphabet: `1-9`, `A-Z` & `a-z` without `0`, `I`, `O` & `l`, which most formats use.
    Bitcoin,

    /// The Ripple alphabet, which starts with `r`.
    Ripple,

    /// The Flickr alphabet: the Bitcoin alphabet with the lowercase letters first.
    Flickr,
}

/// The value of a char that is not in the alphabet.
///
/// # Note
/// - It has the top bit, so it's not a value, & it has no bits of the values, so it decodes as `0`.
pub(crate) const INVALID: u8 = 0x80;

/// The values of the Bitcoin chars, indexed by char.
static BITCOIN_VALUES: [u8; 256] = values(Alphabet::Bitcoin);

/// The values of the Ripple chars, indexed by char.
static RIPPLE_VALUES: [u8; 256] = values(Alphabet::Ripple);

/// The values of the Flickr chars, indexed by char.
static FLICKR_VALUES: [u8; 256] = values(Alphabet::Flickr);

/// Creates the values of the chars of the `alphabet`, indexed by char, with `INVALID` for the other bytes.
const fn values(alphabet: Alphabet) -> [u8; 256] {
    let chars: &[u8; 58] = alphabet.chars();
    let mut values: [u8; 256] = [INVALID; 256];
    let mut i: usize = 0;
    while i < 58 {
        values[chars[i] as usize] = i as u8;
        i += 1;
    }
    values
}

impl Alphabet {
    //! Chars

    /// Gets the 58 chars, indexed by value.
    #[inline(always)]
    pub(crate) const fn chars(&self) -> &'static [u8; 58] {
        match self {
            Self::Bitcoin => b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz",
            Self::Ripple => b"rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz",
            Self::Flickr => b"123456789abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ",
        }
    }

    /// Gets the values of the chars, indexed by char, with `INVALID` for the other bytes.
    #[inline(always)]
    pub(crate) fn values(&self) -> &'static [u8; 256] {
        match self {
            Self::Bitcoin => &BITCOIN_VALUES,
            Self::Ripple => &RIPPLE_VALUES,
            Self::Flickr => &FLICKR_VALUES,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::base_58::Alphabet;
    use crate::data::base_58::alphabet::INVALID;

    #[test]
    fn chars_values() {
        for alphabet in [Alphabet::Bitcoin, Alphabet::Ripple, Alphabet::Flickr] {
            let chars: &[u8; 58] = alphabet.chars();
            for c in 0u8..=255 {
                let expected: u8 = match chars.iter().position(|a| *a == c) {
                    Some(value) => value as u8,
                    None => INVALID,
                };
                assert_eq!(
                    alphabet.values()[c as usize],
                    expected,
                    "alphabet={alphabet:?} c={c:#04X}"
                );
            }
            for c in chars {
                assert!(
                    c.is_ascii_alphanumeric() && !b"0IOl".contains(c),
                    "alphabet={alphabet:?} c={c:#04X}"
                );
            }
        }
    }
}
