#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub(crate) use avx2::*;
#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon",
    not(miri)
))]
pub(crate) use neon::*;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod avx2;
#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon",
    not(miri)
))]
mod neon;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod ssse3;

#[cfg(test)]
#[cfg(not(miri))]
mod tests;
