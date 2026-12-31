use crate::Error;
use crate::Error::InsufficientTargetSpace;
use crate::hex::Hex;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The byte around the output.
///
/// # Note
/// - It changes if something is written past the output.
const GUARD: u8 = 0xA5;

/// Converts the `data` to a human-readable hex string.
///
/// # Example
/// `&[255, 255, 255]` becomes `FFFF:FF`.
#[must_use]
pub fn hex(data: &[u8]) -> String {
    let mut s: String = String::with_capacity(data.len() * 3);

    for (i, b) in data.iter().enumerate() {
        if i != 0 && i % 2 == 0 {
            s.push(':');
        }
        let [a, b]: [u8; 2] = Hex::UPPER.encode_byte(*b);
        s.push(a as char);
        s.push(b as char);
    }

    s
}

/// Gets the next pseudo-random byte.
///
/// # Note
/// - The same `seed` gives the same bytes in every run.
pub(super) fn next_byte(seed: &mut u64) -> u8 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 33) as u8
}

/// Tests the [Encoder](crate::Encoder) or [Decoder](crate::Decoder) functions.
pub(super) fn test_coder<I, O, LF, SF, AF, VF>(
    test_cases: &[(I, O)],
    len_fn: LF,
    slice_fn: SF,
    append_fn: AF,
    vec_fn: VF,
) where
    I: AsRef<[u8]>,
    O: AsRef<[u8]>,
    LF: Fn(&[u8]) -> Result<usize, Error>,
    SF: Fn(&[u8], &mut [u8]) -> Result<usize, Error>,
    AF: Fn(&[u8], &mut Vec<u8>) -> Result<usize, Error>,
    VF: Fn(&[u8]) -> Result<Vec<u8>, Error>,
{
    for (input, expected) in test_cases {
        let input: &[u8] = input.as_ref();
        let expected: &[u8] = expected.as_ref();

        // Some formats only know the length once they code. Theirs is an upper bound.
        let max_len: usize = len_fn(input).expect("the data is valid");
        assert!(max_len >= expected.len(), "input={}", hex(input));

        test_slice(input, expected, &slice_fn);
        test_append(input, expected, &append_fn);
        let output: Vec<u8> = vec_fn(input).expect("the data is valid");
        assert_eq!(expected, output.as_slice(), "input={}", hex(input));
    }
}

/// Tests that the `slice_fn` codes the `input` as the `expected` output, without writing past it.
///
/// # Note
/// - It also checks that a target 1 byte short fails.
/// - The target of the exact length matters for formats with an upper bound of the length.
fn test_slice<SF>(input: &[u8], expected: &[u8], slice_fn: &SF)
where
    SF: Fn(&[u8], &mut [u8]) -> Result<usize, Error>,
{
    for extra_len in [1, 0] {
        let mut output: Vec<u8> = vec![GUARD; expected.len() + extra_len];
        let result: Result<usize, Error> = slice_fn(input, &mut output);
        assert!(
            matches!(result, Ok(len) if len == expected.len()),
            "input={} result={result:?}",
            hex(input)
        );
        assert_eq!(expected, &output[..expected.len()], "input={}", hex(input));
        assert!(
            output[expected.len()..].iter().all(|b: &u8| *b == GUARD),
            "input={}",
            hex(input)
        );
    }
    test_short_slice(input, expected, slice_fn);
}

/// Tests that the `slice_fn` fails with a target 1 byte shorter than the `expected` output.
fn test_short_slice<SF>(input: &[u8], expected: &[u8], slice_fn: &SF)
where
    SF: Fn(&[u8], &mut [u8]) -> Result<usize, Error>,
{
    if let Some(short_len) = expected.len().checked_sub(1) {
        let mut output: Vec<u8> = vec![GUARD; short_len];
        let result: Result<usize, Error> = slice_fn(input, &mut output);
        assert!(
            matches!(result, Err(InsufficientTargetSpace)),
            "input={} result={result:?}",
            hex(input)
        );
    }
}

/// Tests that the `append_fn` appends the `expected` output of the `input`.
///
/// # Note
/// - It appends to an empty vec and to a vec with a prefix.
fn test_append<AF>(input: &[u8], expected: &[u8], append_fn: &AF)
where
    AF: Fn(&[u8], &mut Vec<u8>) -> Result<usize, Error>,
{
    for prefix_len in [0, 2] {
        let mut output: Vec<u8> = vec![GUARD; prefix_len];
        let result: Result<usize, Error> = append_fn(input, &mut output);
        assert!(
            matches!(result, Ok(len) if len == expected.len()),
            "input={} result={result:?}",
            hex(input)
        );
        assert!(
            output[..prefix_len].iter().all(|b: &u8| *b == GUARD),
            "input={}",
            hex(input)
        );
        assert_eq!(expected, &output[prefix_len..], "input={}", hex(input));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_bytes_into_pairs() {
        let test_cases: &[(&[u8], &str)] = &[
            (&[], ""),
            (&[0x01], "01"),
            (&[0x01, 0x23], "0123"),
            (&[0x01, 0x23, 0x45], "0123:45"),
            (&[0x01, 0x23, 0x45, 0x67], "0123:4567"),
        ];

        for (input, expected) in test_cases {
            let result: String = hex(input);
            assert_eq!(result.as_str(), *expected, "input={input:?}");
        }
    }
}
