use core::mem::MaybeUninit;

/// Views the initialized `slice` as maybe uninitialized bytes.
///
/// # Safety
/// Only initialized bytes may be written through the result, so the `slice` stays initialized.
#[inline(always)]
pub(crate) unsafe fn as_uninit(slice: &mut [u8]) -> &mut [MaybeUninit<u8>] {
    // SAFETY: A `MaybeUninit<u8>` has the layout of a `u8`, and the caller keeps the bytes initialized.
    unsafe { &mut *(slice as *mut [u8] as *mut [MaybeUninit<u8>]) }
}

/// Views the initialized `slice` of `MaybeUninit<u8>` as bytes.
///
/// # Safety
/// Every byte of the `slice` must be initialized.
#[cfg(all(feature = "std", feature = "var-int"))]
#[inline(always)]
pub(crate) unsafe fn assume_init_slice(slice: &[MaybeUninit<u8>]) -> &[u8] {
    // SAFETY: A `MaybeUninit<u8>` has the layout of a `u8`, and the caller ensures every byte is initialized.
    unsafe { &*(slice as *const [MaybeUninit<u8>] as *const [u8]) }
}
