use crate::test::hex;
use crate::test::util::test_coder;
use crate::{Encoder, StringEncoder};
use alloc::string::String;

/// The prefix of a string the encoded data is appended to.
const PREFIX: &str = "guard:";

/// Tests the `encoder`.
pub fn test_encoder<E, I, O>(encoder: &E, test_cases: &[(I, O)])
where
    E: Encoder,
    I: AsRef<[u8]>,
    O: AsRef<[u8]>,
{
    test_coder(
        test_cases,
        |input| Ok(encoder.encoded_len(input)),
        |input, output| encoder.encode_to_slice(input, output),
        |input, output| Ok(encoder.encode_to_vec(input, output)),
        |input| Ok(encoder.encode_as_vec(input)),
    )
}

/// Tests the string `encoder`.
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
/// It appends to an empty string and to a string with a prefix.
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
