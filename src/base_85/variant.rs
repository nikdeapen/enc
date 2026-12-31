/// The value of a char that is not in the alphabet.
///
/// # Note
/// - It has the top bit. The values of the 85 chars don't.
/// - It still decodes without an overflow.
pub(super) const INVALID: u8 = 0x80;

/// The Z85 chars, indexed by value.
const Z85_CHARS: &[u8; 85] =
    b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?&<>()[]{}@%$#";

/// The Ascii85 chars, indexed by value.
const ASCII85_CHARS: &[u8; 85] =
    b"!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstu";

/// The Git chars, indexed by value.
const GIT_CHARS: &[u8; 85] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";

/// The values of the Z85 chars, indexed by char.
static Z85_VALUES: [u8; 256] = values(Variant::Z85);

/// The values of the Ascii85 chars, indexed by char.
static ASCII85_VALUES: [u8; 256] = values(Variant::Ascii85);

/// The values of the Git chars, indexed by char.
static GIT_VALUES: [u8; 256] = values(Variant::Git);

/// The common base-85 variants.
///
/// # Note
/// - They differ in their alphabets and in how they encode a short last block.
#[must_use]
#[non_exhaustive]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Variant {
    /// ZeroMQ's Z85. It pads a short last block with zeros.
    Z85,

    /// Adobe's Ascii85.
    ///
    /// # Note
    /// - It is framed by `<~` and `~>`.
    /// - It encodes a block of 4 zero bytes as `z`.
    Ascii85,

    /// The alphabet of RFC 1924. Git and Python's `b85encode` use it.
    ///
    /// # Note
    /// - A short last block encodes as 1 more char than its bytes, like `b85encode`.
    Git,
}

/// Creates the values of the chars of a variant, indexed by char.
///
/// # Note
/// - The other bytes are `INVALID`.
const fn values(variant: Variant) -> [u8; 256] {
    let chars: &[u8; 85] = variant.chars();
    let mut values: [u8; 256] = [INVALID; 256];
    let mut i: usize = 0;
    while i < 85 {
        values[chars[i] as usize] = i as u8;
        i += 1;
    }
    values
}

impl Variant {
    //! Chars

    /// Gets the 85 chars, indexed by value.
    #[inline(always)]
    pub(super) const fn chars(&self) -> &'static [u8; 85] {
        match self {
            Self::Z85 => Z85_CHARS,
            Self::Ascii85 => ASCII85_CHARS,
            Self::Git => GIT_CHARS,
        }
    }

    /// Gets the values of the chars, indexed by char.
    ///
    /// # Note
    /// - The other bytes are `INVALID`.
    #[inline(always)]
    pub(super) fn values(&self) -> &'static [u8; 256] {
        match self {
            Self::Z85 => &Z85_VALUES,
            Self::Ascii85 => &ASCII85_VALUES,
            Self::Git => &GIT_VALUES,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::base_85::Variant;
    use crate::base_85::variant::INVALID;

    #[test]
    fn chars_values() {
        for variant in [Variant::Z85, Variant::Ascii85, Variant::Git] {
            let chars: &[u8; 85] = variant.chars();
            for c in 0u8..=255 {
                let expected: u8 = match chars.iter().position(|a| *a == c) {
                    Some(value) => value as u8,
                    None => INVALID,
                };
                assert_eq!(
                    variant.values()[c as usize],
                    expected,
                    "variant={variant:?} c={c:#04X}"
                );
            }
            for c in chars {
                assert!(c.is_ascii_graphic(), "variant={variant:?} c={c:#04X}");
            }
        }
        for (value, c) in Variant::Ascii85.chars().iter().enumerate() {
            assert_eq!(*c, b'!' + value as u8, "c={c:#04X}");
        }
    }
}
