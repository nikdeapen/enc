//! Variable-length encoded integers.

pub use impl_var_int::*;

mod impl_var_int;

#[cfg(feature = "std")]
mod impl_var_int_decode;
mod impl_var_int_encode;
