use crate::util::radix_values;

/// The common base-62 alphabets, which have `0-9`, `A-Z` and `a-z` in 2 orders.
#[non_exhaustive]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Alphabet {
    /// The standard alphabet with `0-9`, `A-Z` and `a-z`, which is in ASCII order like GMP's.
    Standard,

    /// The inverted alphabet with `0-9`, `a-z` and `A-Z`.
    Inverted,
}

/// The values of the standard chars, indexed by char.
static STANDARD_VALUES: [u8; 256] = radix_values(Alphabet::Standard.chars());

/// The values of the inverted chars, indexed by char.
static INVERTED_VALUES: [u8; 256] = radix_values(Alphabet::Inverted.chars());

impl Alphabet {
    //! Chars

    /// Gets the 62 chars, indexed by value.
    #[inline(always)]
    pub(crate) const fn chars(&self) -> &'static [u8; 62] {
        match self {
            Self::Standard => b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz",
            Self::Inverted => b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ",
        }
    }

    /// Gets the values of the chars, indexed by char, with `INVALID_DIGIT` for the other bytes.
    #[inline(always)]
    pub(crate) fn values(&self) -> &'static [u8; 256] {
        match self {
            Self::Standard => &STANDARD_VALUES,
            Self::Inverted => &INVERTED_VALUES,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::INVALID_DIGIT;

    #[test]
    fn maps_each_char_to_its_value() {
        for alphabet in [Alphabet::Standard, Alphabet::Inverted] {
            let chars: &[u8; 62] = alphabet.chars();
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
    fn has_every_alphanumeric_char() {
        for alphabet in [Alphabet::Standard, Alphabet::Inverted] {
            for c in 0u8..=255 {
                assert_eq!(
                    alphabet.chars().contains(&c),
                    c.is_ascii_alphanumeric(),
                    "alphabet={alphabet:?} c={c:#04X}"
                );
            }
        }
    }
}
