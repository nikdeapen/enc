use crate::percent::SpecialSet;
use crate::percent::special_set::DebugChars;
use core::fmt::{Debug, Formatter};
use core::iter::FusedIterator;

/// An iterator of the chars of a [SpecialSet], in ascending ASCII order.
#[derive(Clone)]
pub struct SpecialSetIter {
    set: SpecialSet,
}

impl SpecialSetIter {
    //! Construction

    /// Creates a new iterator for the chars of the `set`.
    pub(super) const fn new(set: SpecialSet) -> Self {
        Self { set }
    }
}

impl Iterator for SpecialSetIter {
    type Item = u8;

    fn next(&mut self) -> Option<Self::Item> {
        let c: u8 = self.set.first()?;
        self.set.remove(c);
        Some(c)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len: usize = self.set.len();
        (len, Some(len))
    }
}

impl DoubleEndedIterator for SpecialSetIter {
    fn next_back(&mut self) -> Option<Self::Item> {
        let c: u8 = self.set.last()?;
        self.set.remove(c);
        Some(c)
    }
}

impl ExactSizeIterator for SpecialSetIter {
    fn len(&self) -> usize {
        self.set.len()
    }
}

impl FusedIterator for SpecialSetIter {}

impl Debug for SpecialSetIter {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SpecialSetIter")
            .field("chars", &DebugChars { set: self.set })
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iterates_from_both_ends() {
        let mut iter: SpecialSetIter = SpecialSet::from_chars(b"+-._").iter();
        assert_eq!(iter.len(), 4);
        assert_eq!(iter.size_hint(), (4, Some(4)));
        assert_eq!(iter.next(), Some(b'+'));
        assert_eq!(iter.next_back(), Some(b'_'));
        assert_eq!(iter.len(), 2);
        assert_eq!(format!("{iter:?}"), r#"SpecialSetIter { chars: "-." }"#);
        let cloned: Vec<u8> = iter.clone().collect();
        assert_eq!(cloned, b"-.");
        assert_eq!(iter.next(), Some(b'-'));
        assert_eq!(iter.next_back(), Some(b'.'));
        assert_eq!(iter.next(), None);
        assert_eq!(iter.next_back(), None);
    }

    #[test]
    fn iterates_every_char_in_order() {
        let chars: Vec<u8> = SpecialSet::ALL.iter().collect();
        assert_eq!(chars, b" !\"#$&'()*+,-./:;<=>?@[\\]^_`{|}~");
        let reversed: Vec<u8> = SpecialSet::ALL.iter().rev().collect();
        let expected: Vec<u8> = chars.iter().rev().copied().collect();
        assert_eq!(reversed, expected);
    }
}
