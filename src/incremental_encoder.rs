use crate::Encoder;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// Responsible for encoding data in parts, for data that doesn't fit in memory.
///
/// # Parts
/// The data is encoded in three steps.
/// - The start.
/// - Any number of parts of whole blocks.
/// - The end, with the last bytes that are fewer than a block.
///
/// The parts together encode the same as all the data at once.
///
/// # Note
/// - Hex, base-32, base-45, base-64, base-85 and percent have fixed blocks, so they're incremental.
/// - The formats that encode the data as one big number are not, like base-58.
/// - Bech32 is not either, since its checksum is of all the data.
///
/// # Examples
/// ```
/// use enc::IncrementalEncoder;
/// use enc::base_64::Base64;
///
/// let base_64: Base64 = Base64::STANDARD;
/// assert_eq!(base_64.block_len(), 3);
///
/// let mut target: Vec<u8> = Vec::default();
/// base_64.encode_start(&mut target);
/// base_64.encode_blocks(b"Hello,", &mut target);
/// base_64.encode_end(b" W", &mut target);
/// assert_eq!(target, base_64.encode_as_vec(b"Hello, W"));
/// ```
pub trait IncrementalEncoder: Encoder {
    /// Gets the number of bytes of a block.
    ///
    /// # Note
    /// - The length must be greater than `0`.
    #[must_use]
    fn block_len(&self) -> usize;

    /// Appends what starts the encoded data to the `target`, like the `<~` of Ascii85.
    ///
    /// Returns the length of what was appended.
    fn encode_start(&self, target: &mut Vec<u8>) -> usize {
        let _: &mut Vec<u8> = target;
        0
    }

    /// Appends the encoded `blocks` to the `target`.
    ///
    /// The `blocks` are whole blocks that follow the start or other blocks.
    ///
    /// Returns the length of the encoded `blocks`.
    ///
    /// # Panics
    /// - If `blocks.len()` is not a multiple of `block_len()`.
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    fn encode_blocks(&self, blocks: &[u8], target: &mut Vec<u8>) -> usize {
        let block_len: usize = self.block_len();
        assert!(block_len > 0, "block length must be greater than 0");
        assert!(
            blocks.len().is_multiple_of(block_len),
            "blocks length must be a multiple of the block length"
        );

        self.encode_to_vec(blocks, target)
    }

    /// Appends the encoded `last` bytes and what ends the encoded data to the `target`.
    ///
    /// The `last` bytes are fewer than a block. The end is like the `~>` of Ascii85.
    ///
    /// Returns the length of what was appended.
    ///
    /// # Panics
    /// - If `last.len()` is not less than `block_len()`.
    /// - If the vec would hold more than `isize::MAX` bytes, like any growing vec.
    fn encode_end(&self, last: &[u8], target: &mut Vec<u8>) -> usize {
        let block_len: usize = self.block_len();
        assert!(block_len > 0, "block length must be greater than 0");
        assert!(
            last.len() < block_len,
            "last length must be less than the block length"
        );

        self.encode_to_vec(last, target)
    }
}

impl<T: IncrementalEncoder + ?Sized> IncrementalEncoder for &T {
    fn block_len(&self) -> usize {
        (**self).block_len()
    }

    fn encode_start(&self, target: &mut Vec<u8>) -> usize {
        (**self).encode_start(target)
    }

    fn encode_blocks(&self, blocks: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_blocks(blocks, target)
    }

    fn encode_end(&self, last: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_end(last, target)
    }
}

impl<T: IncrementalEncoder + ?Sized> IncrementalEncoder for &mut T {
    fn block_len(&self) -> usize {
        (**self).block_len()
    }

    fn encode_start(&self, target: &mut Vec<u8>) -> usize {
        (**self).encode_start(target)
    }

    fn encode_blocks(&self, blocks: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_blocks(blocks, target)
    }

    fn encode_end(&self, last: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_end(last, target)
    }
}

impl<T: IncrementalEncoder + ?Sized> IncrementalEncoder for Box<T> {
    fn block_len(&self) -> usize {
        (**self).block_len()
    }

    fn encode_start(&self, target: &mut Vec<u8>) -> usize {
        (**self).encode_start(target)
    }

    fn encode_blocks(&self, blocks: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_blocks(blocks, target)
    }

    fn encode_end(&self, last: &[u8], target: &mut Vec<u8>) -> usize {
        (**self).encode_end(last, target)
    }
}
