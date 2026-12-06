#[cfg(all(feature = "alloc", feature = "data"))]
pub(crate) use append::*;
#[cfg(all(feature = "alloc", feature = "value"))]
pub(crate) use append_unchecked::*;
#[cfg(feature = "std")]
pub use read::*;

#[cfg(all(feature = "alloc", feature = "data"))]
mod append;
#[cfg(all(feature = "alloc", feature = "value"))]
mod append_unchecked;
#[cfg(feature = "std")]
mod read;
