use core::mem::MaybeUninit;

/// Views initialized bytes as maybe uninitialized bytes.
///
/// # Safety
/// - Only initialized bytes may be written through the result. The `slice` must stay initialized.
#[inline(always)]
pub(crate) unsafe fn as_uninit(slice: &mut [u8]) -> &mut [MaybeUninit<u8>] {
    // SAFETY: `MaybeUninit<u8>` has the layout of `u8`. The caller keeps the bytes initialized.
    unsafe { &mut *(slice as *mut [u8] as *mut [MaybeUninit<u8>]) }
}
