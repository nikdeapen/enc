use crate::data::base_85::encode::{ASCII85_END, ASCII85_START};

/// The bits of the whitespace chars below `0x40`: NUL, tab, LF, VT, FF, CR & space.
const WHITESPACE: u64 =
    1 | 1 << b'\t' | 1 << b'\n' | 1 << 0x0B | 1 << 0x0C | 1 << b'\r' | 1 << b' ';

/// Checks if `c` is whitespace, which Ascii85 data can hold anywhere.
#[inline(always)]
pub(crate) const fn is_whitespace(c: u8) -> bool {
    c < 0x40 && (WHITESPACE >> c) & 1 != 0
}

/// The frame of Ascii85 data.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub(crate) enum Frame {
    /// The data is `<~`, the body & `~>`, with nothing around them.
    Exact,

    /// The data has whitespace around its frame, or it has no `<~`.
    Loose,

    /// The data has `<~` but no `~>`.
    Open,
}

/// Splits the Ascii85 `data` into its body, inside the `<~` & `~>`, & its frame.
#[inline]
pub(crate) fn split_frame(data: &[u8]) -> (&[u8], Frame) {
    let start: usize = data
        .iter()
        .position(|c| !is_whitespace(*c))
        .unwrap_or(data.len());
    let end: usize = data
        .iter()
        .rposition(|c| !is_whitespace(*c))
        .map_or(start, |i| i + 1);
    let trimmed: &[u8] = &data[start..end];
    let Some(body) = trimmed.strip_prefix(&ASCII85_START) else {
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

/// Responsible for the parts of an Ascii85 body, in the order `walk` finds them.
///
/// Each function returns `None` to stop the walk.
pub(crate) trait Visitor {
    /// Visits the 5 digits of a group, which can be 85 or more for chars that are not digits.
    fn group(&mut self, digits: [u8; 5]) -> Option<()>;

    /// Visits a `z` at the start of a group, for a block of 4 zero bytes.
    fn zeros(&mut self) -> Option<()>;

    /// Visits a whitespace char.
    fn whitespace(&mut self) -> Option<()>;

    /// Visits the `len` digits of a short last group, from 1 to 4, at the start of the `digits`.
    fn last(&mut self, digits: [u8; 5], len: usize) -> Option<()>;
}

/// Walks the Ascii85 `body` with the `visitor`.
///
/// # Note
/// - A digit is its char minus `!`, so the chars that are not digits are 85 or more.
/// - A `z` is a block of zeros at the start of a group, & elsewhere it is not a digit.
#[inline(always)]
pub(crate) fn walk<V: Visitor>(body: &[u8], visitor: &mut V) -> Option<()> {
    let mut rest: &[u8] = body;
    loop {
        rest = walk_groups(rest, visitor)?;
        if rest.is_empty() {
            return Some(());
        }
        rest = walk_group(rest, visitor)?;
    }
}

/// Walks the groups of 5 digits at the start of the `body`.
///
/// Returns the rest of the `body`, from the first group with a char that is not a digit.
#[inline(always)]
fn walk_groups<'a, V: Visitor>(body: &'a [u8], visitor: &mut V) -> Option<&'a [u8]> {
    let mut rest: &[u8] = body;
    while let Some((group, after)) = rest.split_first_chunk::<5>() {
        let digits: [u8; 5] = group.map(|c| c.wrapping_sub(b'!'));
        if !digits.iter().fold(true, |all, digit| all & (*digit < 85)) {
            break;
        }
        visitor.group(digits)?;
        rest = after;
    }
    Some(rest)
}

/// Walks the next group of the `body` char by char, which skips the whitespace & finds a `z`.
///
/// Returns the rest of the `body`, after the group.
#[inline(never)]
fn walk_group<'a, V: Visitor>(body: &'a [u8], visitor: &mut V) -> Option<&'a [u8]> {
    let mut digits: [u8; 5] = [0; 5];
    let mut len: usize = 0;
    for (i, c) in body.iter().enumerate() {
        if is_whitespace(*c) {
            visitor.whitespace()?;
        } else if *c == b'z' && len == 0 {
            visitor.zeros()?;
            return Some(&body[i + 1..]);
        } else {
            digits[len] = c.wrapping_sub(b'!');
            len += 1;
            if len == 5 {
                visitor.group(digits)?;
                return Some(&body[i + 1..]);
            }
        }
    }
    if len != 0 {
        visitor.last(digits, len)?;
    }
    Some(&[])
}

#[cfg(test)]
mod tests {
    use crate::data::base_85::ascii85::{Frame, Visitor, is_whitespace, split_frame, walk};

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
        fn group(&mut self, digits: [u8; 5]) -> Option<()> {
            self.text += &format!("g{digits:?} ");
            Some(())
        }

        fn zeros(&mut self) -> Option<()> {
            self.text += "z ";
            Some(())
        }

        fn whitespace(&mut self) -> Option<()> {
            self.text += "w ";
            Some(())
        }

        fn last(&mut self, digits: [u8; 5], len: usize) -> Option<()> {
            self.text += &format!("l{:?}", &digits[..len]);
            Some(())
        }
    }

    #[test]
    fn fn_walk() {
        let test_cases: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"!\"#$%", "g[0, 1, 2, 3, 4] "),
            (b"z!!!!!", "z g[0, 0, 0, 0, 0] "),
            (b"!!!!!z", "g[0, 0, 0, 0, 0] z "),
            (b"!!\n!!!z", "w g[0, 0, 0, 0, 0] z "),
            (b"!z!!!", "g[0, 89, 0, 0, 0] "),
            (b"!!!!!uu", "g[0, 0, 0, 0, 0] l[84, 84]"),
            (b" ! ", "w w l[0]"),
            (b"~~~~~", "g[93, 93, 93, 93, 93] "),
            (b"\x01", "l[224]"),
        ];
        for (body, expected) in test_cases {
            let mut parts: Parts = Parts::default();
            assert_eq!(walk(body, &mut parts), Some(()), "body={body:?}");
            assert_eq!(parts.text, *expected, "body={body:?}");
        }
    }
}
