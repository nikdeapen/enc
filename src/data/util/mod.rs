#[cfg(any(feature = "base-64", feature = "hex"))]
pub(crate) use all::*;
#[cfg(any(feature = "base-64", feature = "hex"))]
pub(crate) use as_uninit::*;
#[cfg(all(
    feature = "percent",
    any(
        all(target_arch = "aarch64", target_feature = "neon", not(miri)),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
pub(crate) use copy_short::*;
#[cfg(all(
    any(feature = "base-64", feature = "percent"),
    any(target_arch = "x86", target_arch = "x86_64")
))]
pub(crate) use x86_features::*;

#[cfg(any(feature = "base-64", feature = "hex"))]
mod all;
#[cfg(any(feature = "base-64", feature = "hex"))]
mod as_uninit;
#[cfg(all(
    feature = "percent",
    any(
        all(target_arch = "aarch64", target_feature = "neon", not(miri)),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
mod copy_short;
#[cfg(all(
    any(feature = "base-64", feature = "percent"),
    any(target_arch = "x86", target_arch = "x86_64")
))]
mod x86_features;
