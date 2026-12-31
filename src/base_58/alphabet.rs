use crate::util::radix_values;

/// The values of the Bitcoin chars, indexed by char.
static BITCOIN_VALUES: [u8; 256] = radix_values(Alphabet::Bitcoin.chars());

/// The values of the Ripple chars, indexed by char.
static RIPPLE_VALUES: [u8; 256] = radix_values(Alphabet::Ripple.chars());

/// The values of the Flickr chars, indexed by char.
static FLICKR_VALUES: [u8; 256] = radix_values(Alphabet::Flickr.chars());

/// The common base-58 alphabets.
///
/// # Note
/// - They all leave out the chars that look alike.
#[must_use]
#[non_exhaustive]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Alphabet {
    /// The Bitcoin alphabet. Most formats use it.
    ///
    /// # Note
    /// - It has `1-9`, `A-Z` and `a-z` without `0`, `I`, `O` and `l`.
    Bitcoin,

    /// The Ripple alphabet. It starts with `r`.
    Ripple,

    /// The Flickr alphabet. It's the Bitcoin alphabet with the lowercase letters first.
    Flickr,
}

impl Alphabet {
    //! Chars

    /// Gets the 58 chars, indexed by value.
    #[inline(always)]
    pub(super) const fn chars(&self) -> &'static [u8; 58] {
        match self {
            Self::Bitcoin => b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz",
            Self::Ripple => b"rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz",
            Self::Flickr => b"123456789abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ",
        }
    }

    /// Gets the values of the chars, indexed by char.
    ///
    /// # Note
    /// - The other bytes have `INVALID_DIGIT`.
    #[inline(always)]
    pub(super) const fn values(&self) -> &'static [u8; 256] {
        match self {
            Self::Bitcoin => &BITCOIN_VALUES,
            Self::Ripple => &RIPPLE_VALUES,
            Self::Flickr => &FLICKR_VALUES,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::INVALID_DIGIT;

    #[test]
    fn maps_each_char_to_its_value() {
        for alphabet in [Alphabet::Bitcoin, Alphabet::Ripple, Alphabet::Flickr] {
            let chars: &[u8; 58] = alphabet.chars();
            for c in 0u8..=255 {
                let expected: u8 = match chars.iter().position(|a: &u8| *a == c) {
                    Some(value) => value as u8,
                    None => INVALID_DIGIT,
                };
                assert_eq!(
                    alphabet.values()[c as usize],
                    expected,
                    "alphabet={alphabet:?} c={c:#04X}"
                );
            }
        }
    }

    #[test]
    fn leaves_out_the_chars_that_look_alike() {
        for alphabet in [Alphabet::Bitcoin, Alphabet::Ripple, Alphabet::Flickr] {
            for c in alphabet.chars() {
                assert!(
                    c.is_ascii_alphanumeric() && !b"0IOl".contains(c),
                    "alphabet={alphabet:?} c={c:#04X}"
                );
            }
        }
    }
}
