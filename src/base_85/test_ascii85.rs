use crate::base_85::ascii85::Visitor;
use crate::base_85::encode::encode_ascii85;
use core::mem::MaybeUninit;

/// A visitor that visits like a target without SIMD.
///
/// # Note
/// - It visits every group of the inner visitor one at a time.
pub(super) struct Scalar<'a, V> {
    /// The visitor that gets the parts.
    pub(super) visitor: &'a mut V,
}

impl<V: Visitor> Visitor for Scalar<'_, V> {
    fn group(&mut self, index: usize, digits: [u8; 5]) -> Option<()> {
        self.visitor.group(index, digits)
    }

    fn zeros(&mut self, index: usize) -> Option<()> {
        self.visitor.zeros(index)
    }

    fn whitespace(&mut self, index: usize) -> Option<()> {
        self.visitor.whitespace(index)
    }

    fn last(&mut self, index: usize, digits: [u8; 5], len: usize) -> Option<()> {
        self.visitor.last(index, digits, len)
    }
}

/// Gets Ascii85 bodies of about 500 chars.
///
/// # Note
/// - Each but the first has an edit that the SIMD visitors stop at or check.
/// - The edits are whitespace, a `z` and a char that isn't a digit.
/// - They are also groups that are zero, `u32::MAX` and too big.
pub(super) fn edited_bodies() -> Vec<Vec<u8>> {
    let body: Vec<u8> = unedited_body();
    let mut bodies: Vec<Vec<u8>> = vec![body.clone()];
    for i in 0..body.len() {
        bodies.extend(edits_at(&body, i));
    }
    bodies
}

/// Gets the Ascii85 body of 400 bytes with a block of zeros.
fn unedited_body() -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..400u32).map(|i: u32| (i * 167 + 13) as u8).collect();
    bytes[200..204].fill(0);
    let mut target: Vec<MaybeUninit<u8>> = vec![MaybeUninit::uninit(); 600];
    let len: usize = encode_ascii85(&bytes, &mut target).expect("the target has room");
    target[2..len - 2]
        .iter()
        // SAFETY: The first `len` bytes were initialized above.
        .map(|b: &MaybeUninit<u8>| unsafe { b.assume_init() })
        .collect()
}

/// Gets the copies of the Ascii85 `body` with each edit at the index `i`.
fn edits_at(body: &[u8], i: usize) -> Vec<Vec<u8>> {
    let mut inserted: Vec<u8> = body.to_vec();
    inserted.insert(i, b'\n');
    let mut edits: Vec<Vec<u8>> = vec![inserted];
    for c in *b"zv" {
        let mut replaced: Vec<u8> = body.to_vec();
        replaced[i] = c;
        edits.push(replaced);
    }
    if i.is_multiple_of(5) && i + 5 <= body.len() {
        for group in [b"!!!!!", b"s8W-!", b"s8W-\""] {
            let mut replaced: Vec<u8> = body.to_vec();
            replaced[i..i + 5].copy_from_slice(group);
            edits.push(replaced);
        }
    }
    edits
}
