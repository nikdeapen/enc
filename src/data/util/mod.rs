#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "base-58",
    feature = "base-62",
    feature = "base-64",
    feature = "base-85",
    feature = "hex"
))]
pub(crate) use all::*;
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
    feature = "percent"
))]
pub(crate) use as_uninit::*;
#[cfg(all(
    any(feature = "base-32", feature = "base-64"),
    any(
        all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon",
            not(miri)
        ),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
pub(crate) use char_check::*;
#[cfg(all(
    any(feature = "base-32", feature = "percent"),
    any(
        all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon",
            not(miri)
        ),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
pub(crate) use copy_short::*;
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
    feature = "percent"
))]
pub(crate) use invalid::*;
#[cfg(any(
    feature = "percent",
    all(
        any(feature = "base-32", feature = "base-64"),
        any(
            all(
                target_arch = "aarch64",
                target_endian = "little",
                target_feature = "neon",
                not(miri)
            ),
            target_arch = "x86",
            target_arch = "x86_64",
        )
    )
))]
pub(crate) use nibble_bits::*;
#[cfg(any(feature = "base-36", feature = "base-58", feature = "base-62"))]
pub(crate) use radix::*;
#[cfg(all(
    feature = "base-32",
    any(
        all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon",
            not(miri)
        ),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
pub(crate) use read_short::*;
#[cfg(all(
    any(
        feature = "base-32",
        feature = "base-45",
        feature = "base-64",
        feature = "base-85",
        feature = "hex",
        feature = "percent"
    ),
    any(target_arch = "x86", target_arch = "x86_64")
))]
pub(crate) use x86_features::*;

#[cfg(any(
    feature = "base-32",
    feature = "base-36",
    feature = "base-58",
    feature = "base-62",
    feature = "base-64",
    feature = "base-85",
    feature = "hex"
))]
mod all;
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
    feature = "percent"
))]
mod as_uninit;
#[cfg(all(
    any(feature = "base-32", feature = "base-64"),
    any(
        all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon",
            not(miri)
        ),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
mod char_check;
#[cfg(all(
    any(feature = "base-32", feature = "percent"),
    any(
        all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon",
            not(miri)
        ),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
mod copy_short;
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
    feature = "percent"
))]
mod invalid;
#[cfg(any(
    feature = "percent",
    all(
        any(feature = "base-32", feature = "base-64"),
        any(
            all(
                target_arch = "aarch64",
                target_endian = "little",
                target_feature = "neon",
                not(miri)
            ),
            target_arch = "x86",
            target_arch = "x86_64",
        )
    )
))]
mod nibble_bits;
#[cfg(any(feature = "base-36", feature = "base-58", feature = "base-62"))]
mod radix;
#[cfg(all(
    feature = "base-32",
    any(
        all(
            target_arch = "aarch64",
            target_endian = "little",
            target_feature = "neon",
            not(miri)
        ),
        target_arch = "x86",
        target_arch = "x86_64",
    )
))]
mod read_short;
#[cfg(all(
    any(
        feature = "base-32",
        feature = "base-45",
        feature = "base-64",
        feature = "base-85",
        feature = "hex",
        feature = "percent"
    ),
    any(target_arch = "x86", target_arch = "x86_64")
))]
mod x86_features;
