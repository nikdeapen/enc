use crate::base_85::encode::{ASCII85_END, ASCII85_START};

/// The bits of the whitespace chars below `0x40`. They are NUL, tab, LF, VT, FF, CR and space.
const WHITESPACE: u64 =
    1 | 1 << b'\t' | 1 << b'\n' | 1 << 0x0B | 1 << 0x0C | 1 << b'\r' | 1 << b' ';

/// The frame of Ascii85 data.
#[must_use]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub(super) enum Frame {
    /// The data is `<~`, the body and `~>`. Nothing is around them.
    Exact,

    /// The data has whitespace around its frame or no `<~`.
    Loose,

    /// The data has `<~` but no `~>` at its end.
    Open,
}

/// Responsible for visiting the parts of an Ascii85 body.
///
/// # Note
/// - [walk] visits the parts in the order it finds them.
/// - Each function gets the `index` of the first char of the part in the body.
/// - A function returns `None` to stop the walk.
pub(super) trait Visitor {
    /// Visits the 5 digits of a group.
    ///
    /// # Note
    /// - The `digits` are 85 or more for chars that are not digits.
    fn group(&mut self, index: usize, digits: [u8; 5]) -> Option<()>;

    /// Visits a `z` at the start of a group.
    ///
    /// # Note
    /// - It is a block of 4 zero bytes.
    fn zeros(&mut self, index: usize) -> Option<()>;

    /// Visits a whitespace char.
    fn whitespace(&mut self, index: usize) -> Option<()>;

    /// Visits the digits of a short last group.
    ///
    /// # Note
    /// - They are the first `len` of the `digits`. There are 1 to 4 of them.
    fn last(&mut self, index: usize, digits: [u8; 5], len: usize) -> Option<()>;

    /// Visits as many whole groups as it can at once and gets how many chars it visited.
    ///
    /// # Note
    /// - The groups are the digits at the start of the `rest` up to a char that isn't one.
    /// - It visits a multiple of 5 chars. It can stop before the last of the groups.
    #[inline(always)]
    fn groups(&mut self, _index: usize, _rest: &[u8]) -> Option<usize> {
        Some(0)
    }
}

/// Checks if a char is whitespace.
///
/// # Note
/// - Ascii85 data can have whitespace anywhere but between the 2 chars of the `<~` or the `~>`.
#[inline(always)]
pub(super) const fn is_whitespace(c: u8) -> bool {
    c < 0x40 && (WHITESPACE >> c) & 1 != 0
}

/// Splits Ascii85 data into its body and its frame.
///
/// # Note
/// - The body is inside the `<~` and the `~>`.
#[inline]
pub(super) fn split_frame(data: &[u8]) -> (&[u8], Frame) {
    let trimmed: &[u8] = trim_whitespace(data);
    let Some(body): Option<&[u8]> = trimmed.strip_prefix(&ASCII85_START) else {
        return (
            trimmed.strip_suffix(&ASCII85_END).unwrap_or(trimmed),
            Frame::Loose,
        );
    };
    match body.strip_suffix(&ASCII85_END) {
        Some(body) if trimmed.len() == data.len() => (body, Frame::Exact),
        Some(body) => (body, Frame::Loose),
        None => (body, Frame::Open),
    }
}

/// Gets the data without the whitespace at its start and end.
#[inline(always)]
fn trim_whitespace(data: &[u8]) -> &[u8] {
    let start: usize = whitespace_len(data);
    let end: usize = data
        .iter()
        .rposition(|c: &u8| !is_whitespace(*c))
        .map_or(start, |i: usize| i + 1);
    &data[start..end]
}

/// Gets the length of the whitespace at the start of the data.
#[inline(always)]
fn whitespace_len(data: &[u8]) -> usize {
    data.iter()
        .position(|c: &u8| !is_whitespace(*c))
        .unwrap_or(data.len())
}

/// Gets the length of the start of Ascii85 data that decodes on its own.
///
/// # Note
/// - The start is the `<~` and the whole groups, with the whitespace among them.
/// - The scan stops at a char that is not whitespace, a digit or a `z` at the start of a group.
/// - The `~` of the `~>` is one such char.
pub(super) fn decodable_len(data: &[u8]) -> usize {
    let start: usize = groups_start(data);
    let mut len: usize = start;
    let mut digits: usize = 0;
    for (i, c) in data.iter().enumerate().skip(start) {
        match *c {
            c if is_whitespace(c) => {
                if digits == 0 {
                    len = i + 1;
                }
            }
            b'z' if digits == 0 => len = i + 1,
            b'!'..=b'u' => {
                digits += 1;
                if digits == 5 {
                    digits = 0;
                    len = i + 1;
                }
            }
            _ => break,
        }
    }
    len
}

/// Gets the index where the groups of Ascii85 data start.
///
/// # Note
/// - It's after the leading whitespace and any `<~`.
#[inline(always)]
fn groups_start(data: &[u8]) -> usize {
    let start: usize = whitespace_len(data);
    if data[start..].starts_with(&ASCII85_START) {
        start + ASCII85_START.len()
    } else {
        start
    }
}

/// Walks an Ascii85 body with a visitor.
///
/// # Note
/// - It's `None` if the `visitor` stops the walk.
/// - A digit is its char minus `!`. So the chars that are not digits are 85 or more.
/// - A `z` is a block of zeros at the start of a group. Elsewhere it is not a digit.
#[inline(always)]
pub(super) fn walk<V: Visitor>(body: &[u8], visitor: &mut V) -> Option<()> {
    let mut rest: &[u8] = body;
    loop {
        rest = walk_groups(body.len(), rest, visitor)?;
        if rest.is_empty() {
            return Some(());
        }
        rest = walk_group(body.len(), rest, visitor)?;
    }
}

/// Walks the groups of 5 digits at the start of the rest of a body and gets the rest after them.
///
/// # Note
/// - The rest after them starts at the first group that is not 5 digits.
/// - It's `None` if the `visitor` stops the walk.
#[inline(always)]
fn walk_groups<'a, V: Visitor>(
    body_len: usize,
    rest: &'a [u8],
    visitor: &mut V,
) -> Option<&'a [u8]> {
    let visited: usize = visitor.groups(body_len - rest.len(), rest)?;
    let mut rest: &[u8] = &rest[visited..];
    while let Some((group, after)) = rest.split_first_chunk::<5>() {
        let digits: [u8; 5] = group.map(|c: u8| c.wrapping_sub(b'!'));
        if !digits
            .iter()
            .fold(true, |all: bool, digit: &u8| all & (*digit < 85))
        {
            break;
        }
        visitor.group(body_len - rest.len(), digits)?;
        rest = after;
    }
    Some(rest)
}

/// Walks the next group of the rest of a body char by char and gets the rest after it.
///
/// # Note
/// - It visits the whitespace before and in the group. A `z` is a group of its own.
/// - It's `None` if the `visitor` stops the walk.
#[inline(never)]
fn walk_group<'a, V: Visitor>(
    body_len: usize,
    rest: &'a [u8],
    visitor: &mut V,
) -> Option<&'a [u8]> {
    let offset: usize = body_len - rest.len();
    let mut digits: [u8; 5] = [0; 5];
    let mut len: usize = 0;
    let mut start: usize = offset;
    for (i, c) in rest.iter().enumerate() {
        if is_whitespace(*c) {
            visitor.whitespace(offset + i)?;
        } else if *c == b'z' && len == 0 {
            visitor.zeros(offset + i)?;
            return Some(&rest[i + 1..]);
        } else {
            start = if len == 0 { offset + i } else { start };
            digits[len] = c.wrapping_sub(b'!');
            len += 1;
            if len == 5 {
                visitor.group(start, digits)?;
                return Some(&rest[i + 1..]);
            }
        }
    }
    if len != 0 {
        visitor.last(start, digits, len)?;
    }
    Some(&[])
}

/// A visitor that visits every group of the `V` one at a time, like a target without SIMD.
#[cfg(test)]
pub(crate) struct Scalar<'a, V> {
    /// The visitor that gets the parts.
    pub(crate) visitor: &'a mut V,
}

#[cfg(test)]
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
/// Each has an edit that the SIMD visitors stop at or check.
///
/// # Note
/// - The edits are whitespace, a `z` and a char that isn't a digit.
/// - They are also groups that are zero, `u32::MAX` and too big.
#[cfg(test)]
pub(crate) fn edited_bodies() -> Vec<Vec<u8>> {
    let body: Vec<u8> = unedited_body();
    let mut bodies: Vec<Vec<u8>> = vec![body.clone()];
    for i in 0..body.len() {
        bodies.extend(edits_at(&body, i));
    }
    bodies
}

/// Gets the Ascii85 body of 400 bytes with a block of zeros.
#[cfg(test)]
fn unedited_body() -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..400u32).map(|i| (i * 167 + 13) as u8).collect();
    bytes[200..204].fill(0);
    let mut target: Vec<core::mem::MaybeUninit<u8>> = vec![core::mem::MaybeUninit::uninit(); 600];
    let len: usize = crate::base_85::encode::encode_ascii85(&bytes, &mut target).unwrap();
    // SAFETY: The first `len` bytes were initialized above.
    target[2..len - 2]
        .iter()
        .map(|b| unsafe { b.assume_init() })
        .collect()
}

/// Gets the copies of the Ascii85 `body` with each edit at the index `i`.
#[cfg(test)]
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

#[cfg(test)]
mod tests {
    use crate::base_85::ascii85::{Frame, Visitor, is_whitespace, split_frame, walk};

    #[test]
    fn fn_is_whitespace() {
        for c in 0u8..=255 {
            let expected: bool = b"\0\t\n\x0B\x0C\r ".contains(&c);
            assert_eq!(is_whitespace(c), expected, "c={c:#04X}");
        }
    }

    #[test]
    fn fn_split_frame() {
        let test_cases: &[(&[u8], &[u8], Frame)] = &[
            (b"", b"", Frame::Loose),
            (b"<~~>", b"", Frame::Exact),
            (b"<~ab~>", b"ab", Frame::Exact),
            (b" <~ab~>\n", b"ab", Frame::Loose),
            (b"<~ a b ~>", b" a b ", Frame::Exact),
            (b"ab~>", b"ab", Frame::Loose),
            (b"ab", b"ab", Frame::Loose),
            (b"\0ab\x0B", b"ab", Frame::Loose),
            (b"<~ab", b"ab", Frame::Open),
            (b"<~>", b">", Frame::Open),
            (b"~>", b"", Frame::Loose),
        ];
        for (data, body, frame) in test_cases {
            assert_eq!(split_frame(data), (*body, *frame), "data={data:?}");
        }
    }

    /// Writes the parts of an Ascii85 body as text, to test the walk.
    #[derive(Default)]
    struct Parts {
        text: String,
    }

    impl Visitor for Parts {
        fn group(&mut self, index: usize, digits: [u8; 5]) -> Option<()> {
            self.text += &format!("{index}g{digits:?} ");
            Some(())
        }

        fn zeros(&mut self, index: usize) -> Option<()> {
            self.text += &format!("{index}z ");
            Some(())
        }

        fn whitespace(&mut self, index: usize) -> Option<()> {
            self.text += &format!("{index}w ");
            Some(())
        }

        fn last(&mut self, index: usize, digits: [u8; 5], len: usize) -> Option<()> {
            self.text += &format!("{index}l{:?}", &digits[..len]);
            Some(())
        }
    }

    #[test]
    fn fn_walk() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"!\"#$%", "0g[0, 1, 2, 3, 4] "),
            (b"z!!!!!", "0z 1g[0, 0, 0, 0, 0] "),
            (b"!!!!!z", "0g[0, 0, 0, 0, 0] 5z "),
            (b"!!\n!!!z", "2w 0g[0, 0, 0, 0, 0] 6z "),
            (b"!z!!!", "0g[0, 89, 0, 0, 0] "),
            (b"!!!!!uu", "0g[0, 0, 0, 0, 0] 5l[84, 84]"),
            (b" ! ", "0w 2w 1l[0]"),
            (b"~~~~~", "0g[93, 93, 93, 93, 93] "),
            (b"\x01", "0l[224]"),
            (b"!!!!!!!!!!", "0g[0, 0, 0, 0, 0] 5g[0, 0, 0, 0, 0] "),
            (b"!!!!! z!", "0g[0, 0, 0, 0, 0] 5w 6z 7l[0]"),
        ];
        for (body, expected) in test_cases {
            let mut parts: Parts = Parts::default();
            assert_eq!(walk(body, &mut parts), Some(()), "body={body:?}");
            assert_eq!(parts.text, *expected, "body={body:?}");
        }
    }
}
