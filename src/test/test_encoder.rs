use crate::test::{hex, test_coder};
use crate::{Encoder, StringEncoder};
use alloc::string::String;
use alloc::vec::Vec;

/// The prefix of a string the encoded data is appended to.
const PREFIX: &str = "guard:";

/// Tests the functions of an [Encoder].
pub fn test_encoder<E, I, O>(encoder: &E, test_cases: &[(I, O)])
where
    E: Encoder,
    I: AsRef<[u8]>,
    O: AsRef<[u8]>,
{
    test_coder(
        test_cases,
        |input: &[u8]| Ok(encoder.encoded_len(input)),
        |input: &[u8], output: &mut [u8]| encoder.encode_to_slice(input, output),
        |input: &[u8], output: &mut Vec<u8>| Ok(encoder.encode_to_vec(input, output)),
        |input: &[u8]| Ok(encoder.encode_as_vec(input)),
    )
}

/// Tests the functions of a [StringEncoder].
pub fn test_string_encoder<E, I, O>(encoder: &E, test_cases: &[(I, O)])
where
    E: StringEncoder,
    I: AsRef<[u8]>,
    O: AsRef<str> + AsRef<[u8]>,
{
    test_encoder(encoder, test_cases);

    for (input, expected) in test_cases {
        let input: &[u8] = input.as_ref();
        let expected: &str = expected.as_ref();

        test_append_string(encoder, input, expected);
        let output: String = encoder.encode_as_string(input);
        assert_eq!(expected, output, "input={}", hex(input));
    }
}

/// Tests that the `encoder` appends the `expected` string of the `input`.
///
/// # Note
/// - It appends to an empty string and to a string with a prefix.
fn test_append_string<E>(encoder: &E, input: &[u8], expected: &str)
where
    E: StringEncoder,
{
    for prefix in ["", PREFIX] {
        let mut output: String = String::from(prefix);
        assert_eq!(
            encoder.encode_to_string(input, &mut output),
            expected.len(),
            "input={}",
            hex(input)
        );
        assert_eq!(&output[..prefix.len()], prefix, "input={}", hex(input));
        assert_eq!(&output[prefix.len()..], expected, "input={}", hex(input));
    }
}
