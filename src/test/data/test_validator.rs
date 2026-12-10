use crate::test::hex;
use crate::{Error, Validator};
use alloc::format;
use alloc::string::{String, ToString};

/// Tests the `validator`, with `is_valid` & `validate`.
pub fn test_validator<V, I>(validator: &V, test_cases: &[(I, bool)])
where
    V: Validator,
    I: AsRef<[u8]>,
{
    for (input, expected) in test_cases {
        let input: &[u8] = input.as_ref();

        let result: bool = validator.is_valid(input);
        assert_eq!(result, *expected, "input={}", hex(input));

        let result: bool = validator.validate(input).is_ok();
        assert_eq!(result, *expected, "input={}", hex(input));
    }
}

/// Tests that the `validator` fails to validate each invalid input with its reason.
pub fn test_invalid_reasons<V, I, R>(validator: &V, test_cases: &[(I, R)])
where
    V: Validator,
    I: AsRef<[u8]>,
    R: AsRef<str>,
{
    test_reasons(test_cases, |input| validator.validate(input));
}

/// Tests the `validator`, with `is_canonical` & `validate_canonical`.
pub fn test_canonical<V, I>(validator: &V, test_cases: &[(I, bool)])
where
    V: Validator,
    I: AsRef<[u8]>,
{
    for (input, expected) in test_cases {
        let input: &[u8] = input.as_ref();

        let result: bool = validator.is_canonical(input);
        assert_eq!(result, *expected, "input={}", hex(input));

        let result: bool = validator.validate_canonical(input).is_ok();
        assert_eq!(result, *expected, "input={}", hex(input));
    }
}

/// Tests that the `validator` fails to validate each input that isn't canonical with its reason.
pub fn test_non_canonical_reasons<V, I, R>(validator: &V, test_cases: &[(I, R)])
where
    V: Validator,
    I: AsRef<[u8]>,
    R: AsRef<str>,
{
    test_reasons(test_cases, |input| validator.validate_canonical(input));
}

/// Tests that the `validate` fn fails on each input with its reason.
fn test_reasons<I, R>(test_cases: &[(I, R)], validate: impl Fn(&[u8]) -> Result<(), Error>)
where
    I: AsRef<[u8]>,
    R: AsRef<str>,
{
    for (input, reason) in test_cases {
        let input: &[u8] = input.as_ref();

        let result: Result<(), String> = validate(input).map_err(|e: Error| e.to_string());
        let expected: String = format!("invalid encoded data: {}", reason.as_ref());
        assert_eq!(result, Err(expected), "input={}", hex(input));
    }
}
