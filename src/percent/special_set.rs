use crate::percent::SpecialSetIter;
use crate::util::add_char;
use core::fmt::{Debug, Display, Formatter};

/// A set of special US-ASCII punctuation chars for percent encoding.
///
/// This set is designed to fit into a single [u32] value so that it can be [Copy].
///
/// # Note
/// - The `%` char is not included since it must always be encoded in any percent-encoded string.
/// - The `SPACE` char is included, although it is not defined as a punctuation char.
///
/// # Chars
/// The set can hold these 32 valid chars.
/// ```text
/// 1:  SPACE
/// 4:  !"#$
/// 10: &'()*+,-./
/// 7:  :;<=>?@
/// 6:  [\]^_`
/// 4:  {|}~
/// ```
///
/// # Examples
/// ```
/// use enc::percent::SpecialSet;
///
/// let set: SpecialSet = SpecialSet::from_chars(b"-._~").with(b'/');
/// assert!(set.contains(b'/'));
/// assert_eq!(set.len(), 5);
///
/// // The `%` and the letters and digits are not special chars.
/// assert!(SpecialSet::try_from_chars(b"%").is_none());
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Default)]
pub struct SpecialSet {
    bits: u32,
}

impl SpecialSet {
    //! Constants

    /// The empty set.
    pub const EMPTY: Self = Self { bits: 0 };

    /// The set of all 32 valid special chars.
    pub const ALL: Self = Self { bits: u32::MAX };

    /// The set of valid chars. (in order of both their bit index and their ASCII code)
    const CHARS: &'static [u8; 32] = b" !\"#$&'()*+,-./:;<=>?@[\\]^_`{|}~";

    /// The bit index of each ASCII char in the `CHARS`, with `32` for the other chars.
    const INDEX_TABLE: [u8; 128] = Self::create_index_table();

    /// Creates the bit index of each ASCII char in the `CHARS`, with `32` for the other chars.
    const fn create_index_table() -> [u8; 128] {
        let mut index_table: [u8; 128] = [32; 128];

        let mut i: usize = 0;
        while i < Self::CHARS.len() {
            index_table[Self::CHARS[i] as usize] = i as u8;
            i += 1;
        }

        index_table
    }
}

impl SpecialSet {
    //! Construction

    /// Creates a set with the valid `chars`. Invalid chars are ignored.
    #[must_use]
    pub const fn from_chars(chars: &[u8]) -> Self {
        let mut set: Self = Self::EMPTY;

        let mut i: usize = 0;
        while i < chars.len() {
            set.add(chars[i]);
            i += 1;
        }

        set
    }

    /// Creates a set with the `chars`, or `None` if one of them can't be in the set.
    #[must_use]
    pub const fn try_from_chars(chars: &[u8]) -> Option<Self> {
        let mut set: Self = Self::EMPTY;

        let mut i: usize = 0;
        while i < chars.len() {
            if Self::index_of(chars[i]) == 32 {
                return None;
            }
            set.add(chars[i]);
            i += 1;
        }

        Some(set)
    }
}

impl From<&str> for SpecialSet {
    fn from(chars: &str) -> Self {
        Self::from_chars(chars.as_bytes())
    }
}

impl SpecialSet {
    //! Index

    /// Gets the bit index for `c`.
    ///
    /// Returns `32` for invalid chars.
    #[inline(always)]
    const fn index_of(c: u8) -> usize {
        if c > 0x7F {
            32
        } else {
            Self::INDEX_TABLE[c as usize] as usize
        }
    }
}

impl SpecialSet {
    //! Mutations

    /// Adds `c`. If `c` is invalid or already present, this has no effect.
    pub const fn add(&mut self, c: u8) {
        let index: u32 = Self::index_of(c) as u32;
        if index < 32 {
            self.bits |= 1u32 << index;
        }
    }

    /// Removes `c`. If `c` is invalid or not present, this has no effect.
    pub const fn remove(&mut self, c: u8) {
        let index: u32 = Self::index_of(c) as u32;
        if index < 32 {
            self.bits &= !(1u32 << index);
        }
    }

    /// Creates a copy of this set with `c` added.
    ///
    /// If `c` is invalid or already present, this has no effect.
    #[must_use]
    pub const fn with(mut self, c: u8) -> Self {
        self.add(c);
        self
    }

    /// Creates a copy of this set with `c` removed.
    ///
    /// If `c` is invalid or not present, this has no effect.
    #[must_use]
    pub const fn without(mut self, c: u8) -> Self {
        self.remove(c);
        self
    }

    /// Creates the union of this set and the `other` set.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self {
            bits: self.bits | other.bits,
        }
    }

    /// Creates the intersection of this set and the `other` set.
    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self {
            bits: self.bits & other.bits,
        }
    }

    /// Creates the difference of this set without the chars in the `other` set.
    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self {
            bits: self.bits & !other.bits,
        }
    }
}

impl SpecialSet {
    //! Properties

    /// Checks if the set contains `c`.
    ///
    /// If `c` is invalid, this will return false.
    #[must_use]
    pub const fn contains(self, c: u8) -> bool {
        let index: u32 = Self::index_of(c) as u32;
        index < 32 && (self.bits & (1u32 << index)) != 0
    }

    /// Gets the number of chars in the set.
    #[must_use]
    pub const fn len(self) -> usize {
        self.bits.count_ones() as usize
    }

    /// Checks if the set is empty.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }
}

impl SpecialSet {
    //! Nibble Bits

    /// Adds the bit of the high nibble of each char in the set to the `bits`, by low nibble.
    pub(crate) const fn add_nibble_bits(self, bits: &mut [u8; 16]) {
        let mut i: usize = 0;
        while i < Self::CHARS.len() {
            if self.bits & (1 << i) != 0 {
                add_char(bits, Self::CHARS[i]);
            }
            i += 1;
        }
    }
}

impl SpecialSet {
    //! Iteration

    /// Creates a new iterator for the chars in ascending ASCII order.
    #[must_use]
    pub const fn iter(self) -> SpecialSetIter {
        SpecialSetIter::new(self)
    }

    /// Gets the first char in ascending ASCII order.
    pub(super) const fn first(self) -> Option<u8> {
        if self.bits == 0 {
            None
        } else {
            Some(Self::CHARS[self.bits.trailing_zeros() as usize])
        }
    }

    /// Gets the last char in ascending ASCII order.
    pub(super) const fn last(self) -> Option<u8> {
        if self.bits == 0 {
            None
        } else {
            Some(Self::CHARS[31 - self.bits.leading_zeros() as usize])
        }
    }

    /// Writes the chars into the `buf` and returns them as a [str].
    fn to_str(self, buf: &mut [u8; 32]) -> &str {
        let mut len: usize = 0;
        for c in self.iter() {
            buf[len] = c;
            len += 1;
        }
        // SAFETY: The chars of a set are ASCII, so they're valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(&buf[..len]) }
    }
}

impl IntoIterator for SpecialSet {
    type Item = u8;
    type IntoIter = SpecialSetIter;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for &SpecialSet {
    type Item = u8;
    type IntoIter = SpecialSetIter;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl Display for SpecialSet {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let mut buf: [u8; 32] = [0; 32];
        Display::fmt(self.to_str(&mut buf), f)
    }
}

/// Formats the chars of a [SpecialSet] as a quoted debug string.
pub(super) struct DebugChars {
    /// The set to format.
    pub(super) set: SpecialSet,
}

impl Debug for DebugChars {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let mut buf: [u8; 32] = [0; 32];
        Debug::fmt(self.set.to_str(&mut buf), f)
    }
}

impl Debug for SpecialSet {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SpecialSet")
            .field("chars", &DebugChars { set: *self })
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_set_of_the_valid_chars() {
        const SET: SpecialSet = SpecialSet::from_chars(b"+-.");

        assert_eq!(SET.len(), 3);
        assert_eq!(SpecialSet::EMPTY, SpecialSet::default());
        assert_eq!(SpecialSet::ALL.len(), 32);
        assert_eq!(SpecialSet::ALL, SpecialSet::from_chars(SpecialSet::CHARS));

        // Invalid chars are ignored.
        assert_eq!(SpecialSet::from_chars(b"+A-\x00.\xFF"), SET);
    }

    #[test]
    fn rejects_chars_that_cannot_be_in_a_set() {
        const SET: SpecialSet = SpecialSet::try_from_chars(b"+-.").expect("the chars are valid");
        assert_eq!(SET, SpecialSet::from_chars(b"+-."));

        let test_cases: &[(&[u8], Option<SpecialSet>)] = &[
            (b"", Some(SpecialSet::EMPTY)),
            (b"+-.", Some(SET)),
            (b"+-.-", Some(SET)),
            (b"+A-.", None),
            (b"+-.%", None),
            (b"\x00", None),
            (b"\xFF", None),
        ];
        for (chars, expected) in test_cases {
            let set: Option<SpecialSet> = SpecialSet::try_from_chars(chars);
            assert_eq!(set, *expected, "chars={chars:?}");
        }
    }

    #[test]
    fn combines_sets() {
        const A: SpecialSet = SpecialSet::EMPTY.with(b'+').with(b'-').with(b'.');
        const B: SpecialSet = SpecialSet::from_chars(b"-._");
        assert_eq!(A.without(b'+'), SpecialSet::from_chars(b"-."));
        assert_eq!(A.union(B), SpecialSet::from_chars(b"+-._"));
        assert_eq!(A.intersection(B), SpecialSet::from_chars(b"-."));
        assert_eq!(A.difference(B), SpecialSet::from_chars(b"+"));
    }

    #[test]
    fn adds_each_char() {
        let mut set: SpecialSet = SpecialSet::default();

        for (i, c) in SpecialSet::CHARS.iter().enumerate() {
            assert_eq!(i, set.len(), "c={c:?}");
            assert_eq!(i == 0, set.is_empty(), "c={c:?}");
            assert!(!set.contains(*c), "c={c:?}");
            set.add(*c);
            assert!(set.contains(*c), "c={c:?}");
            assert_eq!(i + 1, set.len(), "c={c:?}");
        }
        assert_eq!(set, SpecialSet::ALL);
    }

    #[test]
    fn removes_each_char() {
        let mut set: SpecialSet = SpecialSet::ALL;

        for (i, c) in SpecialSet::CHARS.iter().enumerate() {
            assert_eq!(32 - i, set.len(), "c={c:?}");
            assert!(set.contains(*c), "c={c:?}");
            set.remove(*c);
            assert!(!set.contains(*c), "c={c:?}");
            assert_eq!(32 - (i + 1), set.len(), "c={c:?}");
        }
        assert!(set.is_empty());
    }

    #[test]
    fn ignores_an_invalid_char() {
        let mut set: SpecialSet = SpecialSet::default();

        set.add(b'\x00');
        assert_eq!(set.len(), 0);

        set.remove(b'\x00');
        assert_eq!(set.len(), 0);
    }

    #[test]
    fn displays_and_iterates_the_chars() {
        let set: SpecialSet = SpecialSet::ALL;
        assert_eq!(set.to_string(), " !\"#$&'()*+,-./:;<=>?@[\\]^_`{|}~");
        assert_eq!(format!("{:>5}", SpecialSet::from_chars(b"+-")), "   +-");

        let via_ref: Vec<u8> = (&SpecialSet::from_chars(b"+-")).into_iter().collect();
        let via_val: Vec<u8> = SpecialSet::from_chars(b"+-").into_iter().collect();
        assert_eq!(via_ref, b"+-");
        assert_eq!(via_val, b"+-");
    }

    #[test]
    fn formats_the_chars_for_debug() {
        let test_cases: &[(SpecialSet, &str)] = &[
            (SpecialSet::EMPTY, r#"SpecialSet { chars: "" }"#),
            (
                SpecialSet::from_chars(b".-+"),
                r#"SpecialSet { chars: "+-." }"#,
            ),
            (
                SpecialSet::from_chars(b" \"\\"),
                r#"SpecialSet { chars: " \"\\" }"#,
            ),
        ];
        for (set, expected) in test_cases {
            assert_eq!(format!("{set:?}"), *expected, "set={set}");
        }

        let all: SpecialSet = SpecialSet::ALL;
        assert_eq!(
            format!("{all:?}"),
            format!("SpecialSet {{ chars: {:?} }}", all.to_string())
        );
    }
}
