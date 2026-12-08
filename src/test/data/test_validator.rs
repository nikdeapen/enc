use crate::Validator;
use crate::test::hex;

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
