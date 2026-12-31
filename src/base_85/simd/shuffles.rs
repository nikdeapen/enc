//! The table shuffles between the chars of whole groups and the digits of quads.
//!
//! # Note
//! - A quad is 4 groups.
//! - The digits of a quad are its 2nd digits, then its 4th, 3rd and 5th.
//! - They pair as the 2 low base-`85^2` digits of each group.

/// The digits of a quad, in order. The 2nd digit is `1`.
const QUAD_DIGITS: [usize; 4] = [1, 3, 2, 4];

/// An index that is out of the range of any table. Its byte is `0` or kept.
const NONE: u8 = 0xFF;

/// The shuffles of the chars of 4 quads and of the 1st digits of their 16 groups into the 80 chars.
///
/// # Note
/// - They shuffle 16 chars at a time.
/// - Each 16 chars are looked up in the quads they span and then in the 1st digits.
/// - The quads they span are `[0]`, `[0, 1]`, `[1, 2]`, `[2, 3]` and `[3]`.
pub(crate) static CHAR_SHUFFLES: [[u8; 16]; 5] = char_shuffles();

/// The shuffles of the chars of 1 quad and of the 1st digits of its 4 groups into the 20 chars.
///
/// # Note
/// - They shuffle 16 and then 4 chars at a time.
pub(crate) static QUAD_CHAR_SHUFFLES: [[u8; 16]; 2] = quad_char_shuffles();

/// The shuffles of 80 digits into the digits of 4 quads. Each is from the 32 digits around it.
pub(crate) static DIGIT_SHUFFLES: [[u8; 16]; 4] = digit_shuffles();

/// The shuffles of 80 digits into the 1st digits of their 16 groups.
///
/// # Note
/// - The first shuffles the first 64 digits. The second shuffles the last 16.
pub(crate) static FIRST_SHUFFLES: [[u8; 16]; 2] = first_shuffles();

/// The shuffles of the 1st digits of 16 groups into the 32-bit lanes of each quad.
pub(crate) static WIDEN_SHUFFLES: [[u8; 16]; 4] = widen_shuffles();

/// The shuffle of 20 digits into the digits of their quad.
///
/// # Note
/// - The digits are loaded as the first 16 and the last 16.
pub(crate) static QUAD_DIGIT_SHUFFLE: [u8; 16] = quad_digit_shuffle();

/// The shuffle of the first 16 of 20 digits into the 1st digits of their 4 groups.
///
/// # Note
/// - The 1st digits are in 32-bit lanes.
pub(crate) static QUAD_FIRST_SHUFFLE: [u8; 16] = WIDEN_FIRST_4;

/// The shuffle of 4 bytes, 5 apart, into 32-bit lanes.
const WIDEN_FIRST_4: [u8; 16] = [
    0, NONE, NONE, NONE, 5, NONE, NONE, NONE, 10, NONE, NONE, NONE, 15, NONE, NONE, NONE,
];

/// Gets the position of a digit of a group in the digits of its quad.
///
/// # Note
/// - The `digit` is from `1` to `4`. The `i` is the index of the group in the quad.
const fn quad_position(digit: usize, i: usize) -> usize {
    let mut position: usize = 0;
    while QUAD_DIGITS[position] != digit {
        position += 1;
    }
    position * 4 + i
}

/// Creates the `CHAR_SHUFFLES`.
const fn char_shuffles() -> [[u8; 16]; 5] {
    let mut shuffles: [[u8; 16]; 5] = [[0; 16]; 5];
    let mut c: usize = 0;
    while c < 80 {
        let output: usize = c / 16;
        let first_quad: usize = output.saturating_sub(1);
        let quads: usize = if output == 0 || output == 4 { 1 } else { 2 };
        let (group, digit): (usize, usize) = (c / 5, c % 5);
        let index: usize = if digit == 0 {
            16 * quads + group
        } else {
            16 * (group / 4 - first_quad) + quad_position(digit, group % 4)
        };
        shuffles[output][c % 16] = index as u8;
        c += 1;
    }
    shuffles
}

/// Creates the `QUAD_CHAR_SHUFFLES`.
const fn quad_char_shuffles() -> [[u8; 16]; 2] {
    let mut shuffles: [[u8; 16]; 2] = [[NONE; 16]; 2];
    let mut c: usize = 0;
    while c < 20 {
        let (group, digit): (usize, usize) = (c / 5, c % 5);
        let index: usize = if digit == 0 {
            16 + group
        } else {
            quad_position(digit, group)
        };
        shuffles[c / 16][c % 16] = index as u8;
        c += 1;
    }
    shuffles
}

/// Creates the `DIGIT_SHUFFLES`.
const fn digit_shuffles() -> [[u8; 16]; 4] {
    let mut shuffles: [[u8; 16]; 4] = [[0; 16]; 4];
    let mut quad: usize = 0;
    while quad < 4 {
        // The 20 digits of the quad are in the 16 digits they start in and the next 16.
        let start: usize = quad * 20 / 16 * 16;
        let mut position: usize = 0;
        while position < 16 {
            let digit: usize = QUAD_DIGITS[position / 4];
            let c: usize = quad * 20 + position % 4 * 5 + digit;
            shuffles[quad][position] = (c - start) as u8;
            position += 1;
        }
        quad += 1;
    }
    shuffles
}

/// Creates the `FIRST_SHUFFLES`.
const fn first_shuffles() -> [[u8; 16]; 2] {
    let mut shuffles: [[u8; 16]; 2] = [[NONE; 16]; 2];
    let mut group: usize = 0;
    while group < 16 {
        let c: usize = group * 5;
        if c < 64 {
            shuffles[0][group] = c as u8;
        } else {
            shuffles[1][group] = (c - 64) as u8;
        }
        group += 1;
    }
    shuffles
}

/// Creates the `WIDEN_SHUFFLES`.
const fn widen_shuffles() -> [[u8; 16]; 4] {
    let mut shuffles: [[u8; 16]; 4] = [[NONE; 16]; 4];
    let mut quad: usize = 0;
    while quad < 4 {
        let mut i: usize = 0;
        while i < 4 {
            shuffles[quad][i * 4] = (quad * 4 + i) as u8;
            i += 1;
        }
        quad += 1;
    }
    shuffles
}

/// Creates the `QUAD_DIGIT_SHUFFLE`.
const fn quad_digit_shuffle() -> [u8; 16] {
    let mut shuffle: [u8; 16] = [0; 16];
    let mut position: usize = 0;
    while position < 16 {
        let c: usize = position % 4 * 5 + QUAD_DIGITS[position / 4];
        // The last 4 chars are at the end of the second load. It starts 4 chars in.
        shuffle[position] = if c < 16 { c } else { 16 + c - 4 } as u8;
        position += 1;
    }
    shuffle
}
