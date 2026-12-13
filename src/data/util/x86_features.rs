#[cfg(target_arch = "x86")]
use core::arch::x86::{__cpuid, __cpuid_count, _xgetbv};
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::{__cpuid, __cpuid_count, _xgetbv};
use core::sync::atomic::{AtomicU8, Ordering};

/// The bit of the `FEATURES` that is set once they are detected.
const DETECTED: u8 = 1;

/// The bit of the `FEATURES` for SSSE3.
const SSSE3: u8 = 2;

/// The bit of the `FEATURES` for AVX2.
const AVX2: u8 = 4;

/// The cached features of the CPU: `0` before the first check, & then the `DETECTED` bit with the bits of the features it supports.
static FEATURES: AtomicU8 = AtomicU8::new(0);

/// Checks if the CPU supports SSSE3.
///
/// # Note
/// - A build with SSSE3 enabled skips the check.
/// - Miri and SGX cannot run `cpuid`, so without SSSE3 enabled in the build it reports no support.
#[cfg(any(
    feature = "base-32",
    feature = "base-45",
    feature = "base-64",
    feature = "base-85",
    feature = "percent"
))]
#[inline(always)]
pub(crate) fn has_ssse3() -> bool {
    if cfg!(target_feature = "ssse3") {
        true
    } else if cfg!(any(miri, target_env = "sgx")) {
        false
    } else {
        features() & SSSE3 != 0
    }
}

/// Checks if the CPU & the OS support AVX2.
///
/// # Note
/// - A build with AVX2 enabled skips the check.
/// - Miri and SGX cannot run `cpuid`, so without AVX2 enabled in the build it reports no support.
#[cfg(any(
    feature = "base-32",
    feature = "base-64",
    feature = "hex",
    feature = "percent"
))]
#[inline(always)]
pub(crate) fn has_avx2() -> bool {
    if cfg!(target_feature = "avx2") {
        true
    } else if cfg!(any(miri, target_env = "sgx")) {
        false
    } else {
        features() & AVX2 != 0
    }
}

/// Gets the cached features, which are detected on the first call.
#[inline(always)]
fn features() -> u8 {
    match FEATURES.load(Ordering::Relaxed) {
        0 => detect_features(),
        features => features,
    }
}

/// Detects & caches the features.
#[cold]
#[inline(never)]
fn detect_features() -> u8 {
    let mut features: u8 = DETECTED;
    if is_ssse3_supported() {
        features |= SSSE3;
    }
    if is_avx2_supported() {
        features |= AVX2;
    }
    FEATURES.store(features, Ordering::Relaxed);
    features
}

/// Checks if the CPU supports SSSE3.
fn is_ssse3_supported() -> bool {
    max_leaf() >= 1 && cpuid_1_ecx() & (1 << 9) != 0
}

/// Checks if the CPU supports AVX2, & if the OS saves the 256-bit registers.
fn is_avx2_supported() -> bool {
    // The OS enables `xgetbv` with OSXSAVE, & the CPU has AVX.
    let osxsave_avx: u32 = (1 << 27) | (1 << 28);
    if max_leaf() < 7 || cpuid_1_ecx() & osxsave_avx != osxsave_avx {
        return false;
    }
    // SAFETY: The OSXSAVE bit means the OS enabled `xgetbv`.
    let state: u64 = unsafe { _xgetbv(0) };
    // The OS saves the XMM & YMM registers.
    if state & 0b110 != 0b110 {
        return false;
    }
    // `__cpuid_count` is a safe fn on newer Rust versions.
    #[allow(unused_unsafe)]
    // SAFETY: Every x86 target of Rust is at least an i586, which has `cpuid`, and leaf 7 is only read when leaf 0 reports it.
    let ebx: u32 = unsafe { __cpuid_count(7, 0).ebx };
    ebx & (1 << 5) != 0
}

/// Gets the highest leaf of `cpuid`.
fn max_leaf() -> u32 {
    // `__cpuid` is a safe fn on newer Rust versions.
    #[allow(unused_unsafe)]
    // SAFETY: Every x86 target of Rust is at least an i586, which has `cpuid`.
    unsafe {
        __cpuid(0).eax
    }
}

/// Gets the `ecx` register of `cpuid` leaf 1.
///
/// # Note
/// - The CPU must have the leaf, which `max_leaf` reports.
fn cpuid_1_ecx() -> u32 {
    // `__cpuid` is a safe fn on newer Rust versions.
    #[allow(unused_unsafe)]
    // SAFETY: Every x86 target of Rust is at least an i586, which has `cpuid`, and the caller checks leaf 1.
    unsafe {
        __cpuid(1).ecx
    }
}

#[cfg(test)]
#[cfg(not(miri))]
mod tests {
    #[cfg(any(
        feature = "base-32",
        feature = "base-64",
        feature = "hex",
        feature = "percent"
    ))]
    use crate::data::util::x86_features::has_avx2;
    #[cfg(any(
        feature = "base-32",
        feature = "base-45",
        feature = "base-64",
        feature = "base-85",
        feature = "percent"
    ))]
    use crate::data::util::x86_features::has_ssse3;

    #[test]
    #[cfg(any(
        feature = "base-32",
        feature = "base-45",
        feature = "base-64",
        feature = "base-85",
        feature = "percent"
    ))]
    fn fn_has_ssse3() {
        assert_eq!(has_ssse3(), std::is_x86_feature_detected!("ssse3"));
        assert_eq!(has_ssse3(), std::is_x86_feature_detected!("ssse3"));
    }

    #[test]
    #[cfg(any(
        feature = "base-32",
        feature = "base-64",
        feature = "hex",
        feature = "percent"
    ))]
    fn fn_has_avx2() {
        assert_eq!(has_avx2(), std::is_x86_feature_detected!("avx2"));
        assert_eq!(has_avx2(), std::is_x86_feature_detected!("avx2"));
    }
}
