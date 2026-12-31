use arbitrary::Arbitrary;

/// An edit of encoded data.
///
/// # Note
/// - A few edits turn valid data into data that is almost valid.
#[must_use]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Arbitrary)]
pub enum Edit {
    /// Replaces the char at the index with the byte.
    Replace(u16, u8),

    /// Replaces the char at the first index with the char at the second index.
    Copy(u16, u16),

    /// Inserts the byte at the index.
    Insert(u16, u8),

    /// Removes the char at the index.
    Remove(u16),
}

impl Edit {
    //! Editing

    /// Applies the edit to the data.
    ///
    /// # Note
    /// - The indexes wrap around the length of the `data`. An insert can also be at the end.
    pub fn apply(&self, data: &mut Vec<u8>) {
        let len: usize = data.len();
        match *self {
            Self::Replace(i, b) if len > 0 => data[i as usize % len] = b,
            Self::Copy(i, j) if len > 0 => data[i as usize % len] = data[j as usize % len],
            Self::Insert(i, b) => data.insert(i as usize % (len + 1), b),
            Self::Remove(i) if len > 0 => {
                data.remove(i as usize % len);
            }
            _ => {}
        }
    }
}
