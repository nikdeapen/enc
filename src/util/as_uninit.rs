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
