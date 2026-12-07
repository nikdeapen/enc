#[cfg(target_arch = "x86")]
use core::arch::x86::__cpuid;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::__cpuid;
use core::sync::atomic::{AtomicU8, Ordering};

/// The cached SSSE3 support: `0` before the first check, then `1` without it & `2` with it.
static SSSE3: AtomicU8 = AtomicU8::new(0);

/// Checks if the CPU supports SSSE3.
///
/// # Note
/// - A build with SSSE3 enabled skips the check.
/// - Miri can't run `cpuid`, so without SSSE3 enabled in the build it reports no support.
#[inline(always)]
pub(crate) fn has_ssse3() -> bool {
    if cfg!(target_feature = "ssse3") {
        true
    } else if cfg!(miri) {
        false
    } else {
        match SSSE3.load(Ordering::Relaxed) {
            0 => detect_ssse3(),
            state => state == 2,
        }
    }
}

/// Detects & caches the SSSE3 support.
#[cold]
#[inline(never)]
fn detect_ssse3() -> bool {
    let supported: bool = cpuid_1_ecx() & (1 << 9) != 0;
    SSSE3.store(if supported { 2 } else { 1 }, Ordering::Relaxed);
    supported
}

/// Gets the `ecx` register of `cpuid` leaf 1, or `0` if the CPU doesn't have the leaf.
fn cpuid_1_ecx() -> u32 {
    // `__cpuid` is a safe fn on newer Rust versions.
    #[allow(unused_unsafe)]
    // SAFETY: Every x86 target of Rust is at least an i586, which has `cpuid`, and leaf 1 is only read when leaf 0 reports it.
    unsafe {
        if __cpuid(0).eax >= 1 {
            __cpuid(1).ecx
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::data::util::x86_features::has_ssse3;

    #[test]
    #[cfg(not(miri))]
    fn fn_has_ssse3() {
        assert_eq!(has_ssse3(), std::is_x86_feature_detected!("ssse3"));
        assert_eq!(has_ssse3(), std::is_x86_feature_detected!("ssse3"));
    }
}
