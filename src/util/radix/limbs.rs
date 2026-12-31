use core::mem::MaybeUninit;

/// A big number in 32-bit limbs.
///
/// # Note
/// - The top limb is in a register. The lower limbs are at the front of a target.
/// - The lower limbs are from the least significant. A new limb goes after the others.
/// - The coded number takes at least as many bytes as the lower limbs. So they stay in its bytes.
pub(super) struct Limbs<'a> {
    target: &'a mut [MaybeUninit<u8>],

    /// The number of lower limbs.
    lower_len: usize,

    top: u32,
}

impl<'a> Limbs<'a> {
    //! Construction

    /// Creates the [Limbs] of `0`.
    #[inline(always)]
    pub(super) fn new(target: &'a mut [MaybeUninit<u8>]) -> Self {
        Self {
            target,
            lower_len: 0,
            top: 0,
        }
    }
}

impl Limbs<'_> {
    //! Properties

    /// Gets the top limb.
    ///
    /// # Note
    /// - It's only `0` when the number is `0`.
    #[inline(always)]
    pub(super) fn top(&self) -> u32 {
        self.top
    }

    /// Gets the lower limbs, from the least significant.
    #[inline(always)]
    fn lower(&mut self) -> &mut [[u8; 4]] {
        let lower: &mut [MaybeUninit<u8>] = &mut self.target[..self.lower_len * 4];
        // SAFETY: The lower limbs were written when they were pushed.
        // The target is only written with initialized bytes.
        let lower: &mut [u8] = unsafe { &mut *(lower as *mut [MaybeUninit<u8>] as *mut [u8]) };
        lower.as_chunks_mut::<4>().0
    }
}

impl Limbs<'_> {
    //! Arithmetic

    /// Updates each limb from the least significant.
    ///
    /// # Note
    /// - It's `None` if the target is too short for the new limbs.
    /// - The `update_fn` maps a limb and a carry to a limb and a carry.
    /// - The first carry is the `carry`. The last carry is pushed as new top limbs in the `base`.
    #[inline(always)]
    pub(super) fn update<F>(&mut self, carry: u64, base: u64, update_fn: F) -> Option<()>
    where
        F: Fn(u32, u64) -> (u32, u64),
    {
        let mut carry: u64 = carry;
        for limb in self.lower() {
            let (value, next): (u32, u64) = update_fn(u32::from_ne_bytes(*limb), carry);
            *limb = value.to_ne_bytes();
            carry = next;
        }
        let (top, carry): (u32, u64) = update_fn(self.top, carry);
        self.top = top;
        self.push_carry(carry, base)
    }

    /// Pushes a carry as new top limbs.
    ///
    /// # Note
    /// - It's `None` if the target is too short for the new limbs.
    /// - The new limbs are in the `base`.
    #[inline(always)]
    fn push_carry(&mut self, carry: u64, base: u64) -> Option<()> {
        let mut carry: u64 = carry;
        while carry > 0 {
            self.push((carry % base) as u32)?;
            carry /= base;
        }
        Some(())
    }

    /// Pushes the top limb after the lower limbs and sets the new top limb.
    ///
    /// # Note
    /// - It's `None` if the target is too short for the limb.
    #[inline(always)]
    fn push(&mut self, top: u32) -> Option<()> {
        let start: usize = self.lower_len * 4;
        let limb: &mut [MaybeUninit<u8>] = self.target.get_mut(start..start + 4)?;
        limb.copy_from_slice(&self.top.to_ne_bytes().map(MaybeUninit::new));
        self.lower_len += 1;
        self.top = top;
        Some(())
    }
}

impl Limbs<'_> {
    //! Writing

    /// Writes the number at the front of the target and gets its length.
    ///
    /// # Note
    /// - It's `None` if the target is too short.
    /// - The `write_fn` writes each limb.
    /// - The top limb takes `top_len` bytes. Each lower limb takes `limb_len` bytes.
    /// - The `limb_len` must be at least 4.
    #[inline(always)]
    pub(super) fn write<F>(mut self, top_len: usize, limb_len: usize, write_fn: F) -> Option<usize>
    where
        F: Fn(u32, &mut [MaybeUninit<u8>]),
    {
        debug_assert!(limb_len >= 4);
        let len: usize = self.lower_len.checked_mul(limb_len)?.checked_add(top_len)?;
        if len > self.target.len() {
            return None;
        }
        // From the most significant, each limb's bytes start at or after the limb.
        // So the limbs after it are written first.
        self.lower().reverse();
        for index in (0..self.lower_len).rev() {
            let offset: usize = index * 4;
            let bytes: [u8; 4] = [
                // SAFETY: The lower limbs up to `index` were pushed and aren't overwritten yet.
                unsafe { self.target[offset].assume_init() },
                unsafe { self.target[offset + 1].assume_init() },
                unsafe { self.target[offset + 2].assume_init() },
                unsafe { self.target[offset + 3].assume_init() },
            ];
            let start: usize = top_len + index * limb_len;
            write_fn(
                u32::from_ne_bytes(bytes),
                &mut self.target[start..start + limb_len],
            );
        }
        write_fn(self.top, &mut self.target[..top_len]);
        Some(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes the limbs as big-endian bytes and gets how many bytes they are.
    ///
    /// # Note
    /// - It's `None` if the target is too short.
    /// - It leaves out the leading zero bytes.
    fn write_len(limbs: Limbs) -> Option<usize> {
        let top_len: usize = 4 - limbs.top().leading_zeros() as usize / 8;
        let write_fn = |limb: u32, target: &mut [MaybeUninit<u8>]| {
            for (target, b) in target.iter_mut().rev().zip(limb.to_le_bytes()) {
                target.write(b);
            }
        };
        limbs.write(top_len, 4, write_fn)
    }

    /// Updates limbs of `0` to new values.
    ///
    /// # Note
    /// - It's `None` if the target is too short.
    /// - The `values` are from the most significant.
    fn update_all(limbs: &mut Limbs, values: &[u8]) -> Option<()> {
        // Multiplying by `2^32` and adding the next value gives the values as limbs.
        let update_fn = |limb: u32, carry: u64| {
            let product: u64 = ((limb as u64) << 32) + carry;
            (product as u32, product >> 32)
        };
        for value in values {
            limbs.update(*value as u64, 1 << 32, update_fn)?;
        }
        Some(())
    }

    /// Gets the first bytes of the target.
    ///
    /// # Note
    /// - The first `len` bytes must be written.
    fn initialized(target: &[MaybeUninit<u8>], len: usize) -> Vec<u8> {
        target[..len]
            .iter()
            // SAFETY: The write wrote the first `len` bytes.
            .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
            .collect()
    }

    #[test]
    fn writes_the_updated_limbs() {
        #[allow(clippy::type_complexity)]
        let test_cases: &[(&[u8], usize, Option<&[u8]>)] = &[
            // (values, target_len, written)
            (&[], 0, Some(&[])),
            (&[1], 1, Some(&[1])),
            (&[1, 2, 3], 9, Some(&[1, 0, 0, 0, 2, 0, 0, 0, 3])),
            (&[1, 2, 3], 12, Some(&[1, 0, 0, 0, 2, 0, 0, 0, 3])),
            (&[1, 2, 3], 8, None),
            (&[1, 2, 3], 4, None),
        ];
        for (values, target_len, expected) in test_cases {
            let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); *target_len];
            let mut limbs: Limbs = Limbs::new(&mut target);
            let len: Option<usize> =
                update_all(&mut limbs, values).and_then(|_: ()| write_len(limbs));
            let written: Option<Vec<u8>> = len.map(|len: usize| initialized(&target, len));
            assert_eq!(
                written.as_deref(),
                *expected,
                "values={values:?} target_len={target_len}"
            );
        }
    }
}
