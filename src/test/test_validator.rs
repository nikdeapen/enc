use crate::test::hex;
use crate::{Error, Validator};
use alloc::format;
use alloc::string::{String, ToString};

/// Tests [Validator::is_valid] and [Validator::validate].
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

/// Tests that [Validator::validate] fails with the index and reason of each error.
pub fn test_invalid_reasons<V, I, R>(validator: &V, test_cases: &[(I, Option<usize>, R)])
where
    V: Validator,
    I: AsRef<[u8]>,
    R: AsRef<str>,
{
    test_reasons(test_cases, |input: &[u8]| validator.validate(input));
}

/// Tests [Validator::is_canonical] and [Validator::validate_canonical].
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

/// Tests that [Validator::validate_canonical] fails with the index and reason of each error.
pub fn test_non_canonical_reasons<V, I, R>(validator: &V, test_cases: &[(I, Option<usize>, R)])
where
    V: Validator,
    I: AsRef<[u8]>,
    R: AsRef<str>,
{
    test_reasons(test_cases, |input: &[u8]| {
        validator.validate_canonical(input)
    });
}

/// Tests that the `validate` fn fails with the index and reason of each error.
fn test_reasons<I, R>(
    test_cases: &[(I, Option<usize>, R)],
    validate: impl Fn(&[u8]) -> Result<(), Error>,
) where
    I: AsRef<[u8]>,
    R: AsRef<str>,
{
    for (input, index, reason) in test_cases {
        let input: &[u8] = input.as_ref();

        let Err(error): Result<(), Error> = validate(input) else {
            panic!("input={} is valid", hex(input));
        };
        assert_eq!(error.index(), *index, "input={}", hex(input));
        let expected: String = match index {
            Some(index) => format!("invalid encoded data at index {index}: {}", reason.as_ref()),
            None => format!("invalid encoded data: {}", reason.as_ref()),
        };
        assert_eq!(error.to_string(), expected, "input={}", hex(input));
    }
}
