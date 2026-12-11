#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub(crate) use avx2::*;
#[cfg(not(any(
    all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon",
        not(miri)
    ),
    target_arch = "x86",
    target_arch = "x86_64",
)))]
pub(crate) use fallback::*;
#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon",
    not(miri)
))]
pub(crate) use neon::*;
#[cfg(any(
    all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon",
        not(miri)
    ),
    target_arch = "x86",
    target_arch = "x86_64",
))]
pub(crate) use nibble_bits::*;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod avx2;
#[cfg(not(any(
    all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon",
        not(miri)
    ),
    target_arch = "x86",
    target_arch = "x86_64",
)))]
mod fallback;
#[cfg(all(
    target_arch = "aarch64",
    target_endian = "little",
    target_feature = "neon",
    not(miri)
))]
mod neon;
#[cfg(any(
    all(
        target_arch = "aarch64",
        target_endian = "little",
        target_feature = "neon",
        not(miri)
    ),
    target_arch = "x86",
    target_arch = "x86_64",
))]
mod nibble_bits;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod ssse3;
