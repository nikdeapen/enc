use crate::bech32::encode::SEPARATOR;

/// Gets the human-readable part of the data.
///
/// # Note
/// - It is the part before the last `1`.
/// - It's `None` if the data has no `1`.
/// - The part is not validated. So it can be in either case and it can be empty.
#[must_use]
pub fn hrp_of<D>(data: &D) -> Option<&[u8]>
where
    D: AsRef<[u8]> + ?Sized,
{
    let data: &[u8] = data.as_ref();
    let separator: usize = data.iter().rposition(|c: &u8| *c == SEPARATOR)?;
    Some(&data[..separator])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gets_the_hrp_before_the_last_separator() {
        let test_cases: &[(&[u8], Option<&[u8]>)] = &[
            (b"npub1qqqq", Some(b"npub")),
            (b"NPUB1QQQQ", Some(b"NPUB")),
            (b"11qqqq", Some(b"1")),
            (b"1qqqq", Some(b"")),
            (b"npub", None),
            (b"", None),
        ];
        for (data, expected) in test_cases {
            assert_eq!(hrp_of(data), *expected, "data={data:?}");
        }
    }
}
