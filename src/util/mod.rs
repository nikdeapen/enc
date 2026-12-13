#[cfg(all(feature = "alloc", feature = "data"))]
pub(crate) use append::*;
#[cfg(all(feature = "alloc", feature = "value"))]
pub(crate) use append_unchecked::*;
#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "base-45",
    feature = "base-58",
    feature = "base-62",
    feature = "base-64",
    feature = "base-85",
    feature = "bech32",
    feature = "hex",
    feature = "percent",
    feature = "value"
))]
pub(crate) use as_uninit::*;
#[cfg(all(feature = "std", feature = "value"))]
pub(crate) use read::*;

#[cfg(all(feature = "alloc", feature = "data"))]
mod append;
#[cfg(all(feature = "alloc", feature = "value"))]
mod append_unchecked;
#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "base-45",
    feature = "base-58",
    feature = "base-62",
    feature = "base-64",
    feature = "base-85",
    feature = "bech32",
    feature = "hex",
    feature = "percent",
    feature = "value"
))]
mod as_uninit;
#[cfg(all(feature = "std", feature = "value"))]
mod read;

#[cfg(all(test, feature = "tokio", feature = "var-int"))]
pub(crate) use block_on::*;

#[cfg(all(test, feature = "tokio", feature = "var-int"))]
mod block_on;
