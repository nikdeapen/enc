#[cfg(feature = "alloc")]
use alloc::sync::Arc;
use core::cmp::Ordering;
use core::hash::{Hash, Hasher};

/// A base-64 coding table.
///
/// The standard & URL-safe tables are static, so they are never allocated and a clone copies a pointer.
///
/// A custom table is atomic reference counted, so it is only allocated when it is created. It needs the `alloc` feature.
#[derive(Clone, Debug)]
pub enum Table<const N: usize> {
    /// A static table.
    Static(&'static [u8; N]),

    /// An atomic reference counted table.
    #[cfg(feature = "alloc")]
    Reference(Arc<[u8; N]>),
}

impl<const N: usize> PartialEq for Table<N> {
    fn eq(&self, other: &Self) -> bool {
        self.table() == other.table()
    }
}

impl<const N: usize> Eq for Table<N> {}

impl<const N: usize> Hash for Table<N> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.table().hash(state)
    }
}

impl<const N: usize> Ord for Table<N> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.table().cmp(other.table())
    }
}

impl<const N: usize> PartialOrd for Table<N> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<const N: usize> Table<N> {
    //! Properties

    /// Gets the raw table.
    pub fn table(&self) -> &[u8; N] {
        match self {
            Self::Static(table) => table,
            #[cfg(feature = "alloc")]
            Self::Reference(table) => table.as_ref(),
        }
    }
}
