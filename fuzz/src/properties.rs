use crate::{Coder, check_serde_decode, check_serde_encode};
use core::any::Any;
use enc::base_85::Base85;
use enc::bech32::{Bech32Values, Segwit};
use enc::{Error, Validated};

/// The byte that fills a target. It catches writes past the length the coder gives for the target.
const GUARD: u8 = 0xA5;

/// The non-empty prefix used to test appending helpers.
const PREFIX: &[u8] = b"prefix:";

/// Checks that the coder encodes the data as canonical data that decodes back to the data.
pub fn check_encode(coder: &dyn Coder, data: &[u8]) {
    if let Some(config) = (coder as &dyn Any).downcast_ref::<Bech32Values<'static>>() {
        check_bech32_regroup(config, data);
    }
    let data: Vec<u8> = coder_input(coder, data);
    let data: &[u8] = &data;
    let expected_decoded: Vec<u8> = round_trip(coder, data);
    let encoded_str: String = coder.encode_as_string(data);
    let encoded: &[u8] = encoded_str.as_bytes();
    assert!(encoded.len() <= coder.encoded_len(data), "coder={coder:?}");
    assert_eq!(coder.encode_as_vec(data), encoded, "coder={coder:?}");
    check_encode_to_vec_and_string(coder, data, &encoded_str);
    check_encode_to_slice(coder, data, encoded);
    check_encoded(coder, encoded, &expected_decoded);
    check_serde_encode(coder, data, &encoded_str, &expected_decoded);
}

/// Checks that the encoded data is canonical and decodes as the expected data.
///
/// # Note
/// - It's also decoded with [Validated].
fn check_encoded(coder: &dyn Coder, encoded: &[u8], expected: &[u8]) {
    assert!(coder.is_valid(encoded), "coder={coder:?}");
    assert!(coder.is_canonical(encoded), "coder={coder:?}");
    assert!(coder.validate(encoded).is_ok(), "coder={coder:?}");
    assert!(coder.validate_canonical(encoded).is_ok(), "coder={coder:?}");
    match coder.decode_as_vec(encoded) {
        Ok(decoded) => assert_eq!(decoded, expected, "coder={coder:?}"),
        Err(error) => panic!("coder={coder:?} error={error:?}"),
    }
    match Validated::new(coder).decode_as_vec(encoded) {
        Ok(decoded) => assert_eq!(decoded, expected, "coder={coder:?}"),
        Err(error) => panic!("coder={coder:?} error={error:?}"),
    }
}

/// Checks the 5-bit regrouping slice and vec helpers of [Bech32Values].
fn check_bech32_regroup(config: &Bech32Values<'_>, data: &[u8]) {
    let values: Vec<u8> = config.bytes_as_values(data);
    assert_eq!(values.len(), config.values_len_for(data.len()));
    assert!(values.iter().all(|v: &u8| *v < 32));
    assert_eq!(config.values_as_bytes(&values), data);
    check_regroup_to_slice(&values, |target: &mut [u8]| {
        config.bytes_to_values(data, target)
    });

    let bytes: Vec<u8> = config.values_as_bytes(data);
    assert_eq!(bytes.len(), config.bytes_len_for(data.len()));
    check_regroup_to_slice(&bytes, |target: &mut [u8]| {
        config.values_to_bytes(data, target)
    });
}

/// Checks that a function writes the expected data into a slice.
///
/// # Note
/// - One target is longer than the `expected` data. Another has its exact length.
/// - A target that is 1 byte shorter fails.
fn check_regroup_to_slice<F>(expected: &[u8], to_slice: F)
where
    F: Fn(&mut [u8]) -> Result<usize, Error>,
{
    let mut target: Vec<u8> = guarded_target(expected.len());
    let written: usize = to_slice(&mut target).expect("the target has room");
    assert_eq!(written, expected.len());
    assert_eq!(&target[..written], expected);
    check_guard_raw(&target, expected.len());
    let mut exact: Vec<u8> = vec![GUARD; expected.len()];
    let written: usize = to_slice(&mut exact).expect("the target has room");
    assert_eq!(written, expected.len());
    assert_eq!(exact, expected);
    if let Some(short) = expected.len().checked_sub(1) {
        let result: Result<usize, Error> = to_slice(&mut target[..short]);
        assert!(matches!(result, Err(Error::InsufficientTargetSpace)));
    }
}

/// Converts the fuzz data into data that the coder can encode.
///
/// # Note
/// - It's 5-bit values for [Bech32Values].
/// - It's a valid segwit version and program for [Segwit].
/// - It's the `data` itself for other coders.
pub fn coder_input(coder: &dyn Coder, data: &[u8]) -> Vec<u8> {
    let any: &dyn Any = coder;
    if any.is::<Bech32Values<'static>>() {
        data.iter().map(|b: &u8| b & 31).collect()
    } else if let Some(segwit) = any.downcast_ref::<Segwit<'static>>() {
        segwit_input_for(segwit, data)
    } else {
        data.to_vec()
    }
}

/// Gets a valid segwit version and program from the fuzz data for `Segwit::BITCOIN`.
pub(crate) fn segwit_input(data: &[u8]) -> Vec<u8> {
    segwit_input_for(&Segwit::BITCOIN, data)
}

/// Gets a valid segwit version and program from the fuzz data for a config.
///
/// # Note
/// - The address fits within 90 chars.
fn segwit_input_for(segwit: &Segwit<'_>, data: &[u8]) -> Vec<u8> {
    let max_program_chars: usize = 90 - segwit.hrp().len() - 8;
    let max_program_bytes: usize = (max_program_chars * 5 / 8).min(40);
    let version: u8 = segwit_version(data.first().copied(), max_program_bytes);
    let program: &[u8] = data.get(1..).unwrap_or_default();
    let len: usize = match version {
        0 if max_program_bytes < 32 || program.len() <= 20 => 20,
        0 => 32,
        _ => program.len().clamp(2, max_program_bytes),
    };
    let mut input: Vec<u8> = vec![version];
    input.extend_from_slice(&program[..program.len().min(len)]);
    input.resize(len + 1, 0);
    input
}

/// Gets a segwit version from the first byte of the fuzz data.
///
/// # Note
/// - Version 0 needs a program of at least 20 bytes. So it's left out when fewer bytes fit.
fn segwit_version(first: Option<u8>, max_program_bytes: usize) -> u8 {
    if max_program_bytes < 20 {
        1 + first.map_or(0, |v: u8| v % 16)
    } else {
        first.map_or(0, |v: u8| v % 17)
    }
}

/// Gets the data to expect after a round trip through the coder.
///
/// # Note
/// - It's the `data` itself, except for Z85.
/// - Z85 pads a short last block with zeros. It decodes the zeros too.
fn round_trip(coder: &dyn Coder, data: &[u8]) -> Vec<u8> {
    let mut decoded: Vec<u8> = data.to_vec();
    if (coder as &dyn Any).downcast_ref::<Base85>() == Some(&Base85::Z85) {
        decoded.resize(data.len().next_multiple_of(4), 0);
    }
    decoded
}

/// Creates a target with guard bytes after its end.
fn guarded_target(len: usize) -> Vec<u8> {
    vec![GUARD; len + 64]
}

/// Checks that the guard bytes after the end of the target were not written.
fn check_guard(coder: &dyn Coder, target: &[u8], len: usize) {
    assert!(
        target[len..].iter().all(|b: &u8| *b == GUARD),
        "coder={coder:?} wrote past the length of {len}"
    );
}

/// Checks that the guard bytes after the end of the target were not written.
fn check_guard_raw(target: &[u8], len: usize) {
    assert!(
        target[len..].iter().all(|b: &u8| *b == GUARD),
        "wrote past the length of {len}"
    );
}

/// Checks that [enc::Encoder::encode_to_vec] keeps an existing non-empty prefix.
///
/// # Note
/// - It checks [enc::StringEncoder::encode_to_string] too.
fn check_encode_to_vec_and_string(coder: &dyn Coder, data: &[u8], encoded: &str) {
    let mut vec: Vec<u8> = PREFIX.to_vec();
    let written: usize = coder.encode_to_vec(data, &mut vec);
    assert_eq!(written, encoded.len(), "coder={coder:?}");
    assert_eq!(&vec[..PREFIX.len()], PREFIX, "coder={coder:?}");
    assert_eq!(&vec[PREFIX.len()..], encoded.as_bytes(), "coder={coder:?}");

    let mut string: String = String::from("prefix:");
    let written: usize = coder.encode_to_string(data, &mut string);
    assert_eq!(written, encoded.len(), "coder={coder:?}");
    assert_eq!(&string[..PREFIX.len()], "prefix:", "coder={coder:?}");
    assert_eq!(&string[PREFIX.len()..], encoded, "coder={coder:?}");
}

/// Checks that [enc::Encoder::encode_to_slice] writes the encoded data.
///
/// # Note
/// - The target has guard bytes after the length from [enc::Encoder::encoded_len].
fn check_encode_to_slice(coder: &dyn Coder, data: &[u8], encoded: &[u8]) {
    let max_len: usize = coder.encoded_len(data);
    let mut target: Vec<u8> = guarded_target(max_len);
    let result: Result<usize, Error> = coder.encode_to_slice(data, &mut target);
    assert!(
        matches!(result, Ok(len) if target[..len] == *encoded),
        "coder={coder:?} result={result:?}"
    );
    check_guard(coder, &target, max_len);
    check_encode_to_exact_slice(coder, data, encoded);
}

/// Checks that [enc::Encoder::encode_to_slice] writes into a target of the exact length.
///
/// # Note
/// - A target that is 1 byte shorter fails.
fn check_encode_to_exact_slice(coder: &dyn Coder, data: &[u8], encoded: &[u8]) {
    let mut exact: Vec<u8> = vec![GUARD; encoded.len()];
    let result: Result<usize, Error> = coder.encode_to_slice(data, &mut exact);
    assert!(
        matches!(result, Ok(len) if len == encoded.len() && exact == encoded),
        "coder={coder:?} result={result:?}"
    );
    if let Some(len) = encoded.len().checked_sub(1) {
        let result: Result<usize, Error> = coder.encode_to_slice(data, &mut exact[..len]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "coder={coder:?} result={result:?}"
        );
    }
}

/// Checks that the coder decodes and validates any data consistently.
///
/// # Note
/// - Decoding never panics.
/// - Decoding only fails on data that is not valid.
/// - Valid data is canonical if and only if re-encoding its decoded bytes yields the same bytes.
pub fn check_decode(coder: &dyn Coder, data: &[u8]) {
    let valid: bool = coder.is_valid(data);
    let canonical: bool = coder.is_canonical(data);
    assert!(valid || !canonical, "coder={coder:?}");
    check_validate_errors(coder, data, valid, canonical);
    let decoded: Result<Vec<u8>, Error> = coder.decode_as_vec(data);
    check_decode_to_slice(coder, data, &decoded);
    check_decode_to_vec(coder, data, &decoded);
    check_validated_decode(coder, data, valid, &decoded);
    check_decoded(coder, data, valid, canonical, &decoded);
}

/// Checks that both validations of the data pass or fail as expected.
///
/// # Note
/// - [enc::Validator::validate] must agree with `valid`.
/// - [enc::Validator::validate_canonical] must agree with `canonical`.
/// - Invalid data must fail both with the same error.
fn check_validate_errors(coder: &dyn Coder, data: &[u8], valid: bool, canonical: bool) {
    let val_error: Option<Error> = check_validate(coder, data, coder.validate(data), valid);
    let canon_error: Option<Error> =
        check_validate(coder, data, coder.validate_canonical(data), canonical);
    if !valid {
        let val_error: Error = val_error.expect("the data is invalid");
        let canon_error: Error = canon_error.expect("the data is invalid");
        assert_eq!(val_error.index(), canon_error.index(), "coder={coder:?}");
        assert_eq!(
            val_error.to_string(),
            canon_error.to_string(),
            "coder={coder:?}"
        );
    }
}

/// Checks that valid data round-trips exactly when it's canonical.
///
/// # Note
/// - The serde deserialization of the `data` is checked too.
fn check_decoded(
    coder: &dyn Coder,
    data: &[u8],
    valid: bool,
    canonical: bool,
    decoded: &Result<Vec<u8>, Error>,
) {
    match decoded {
        Ok(decoded) => {
            if valid {
                let encoded: Vec<u8> = coder.encode_as_vec(decoded);
                assert_eq!(encoded == data, canonical, "coder={coder:?}");
            }
            check_serde_decode(coder, data, valid, decoded);
        }
        Err(error) => {
            assert!(!valid, "coder={coder:?} error={error:?}");
            check_serde_decode(coder, data, false, &[]);
        }
    }
}

/// Checks the result of a validation and gets its error.
///
/// # Note
/// - It's `None` if the data passed the validation.
/// - The `result` must agree with `ok`.
/// - An error must be well-formed.
fn check_validate(
    coder: &dyn Coder,
    data: &[u8],
    result: Result<(), Error>,
    ok: bool,
) -> Option<Error> {
    match result {
        Ok(()) => {
            assert!(ok, "coder={coder:?}");
            None
        }
        Err(error) => {
            assert!(!ok, "coder={coder:?} error={error:?}");
            check_validate_error(coder, data, &error);
            Some(error)
        }
    }
}

/// Checks that the error of a validation is well-formed.
fn check_validate_error(coder: &dyn Coder, data: &[u8], error: &Error) {
    assert!(
        matches!(error, Error::InvalidEncodedData(_)) && error.message().is_some(),
        "coder={coder:?} error={error:?}"
    );
    assert!(
        error.index().is_none_or(|i: usize| i < data.len()),
        "coder={coder:?} error={error:?} len={}",
        data.len()
    );
    assert!(!error.to_string().is_empty(), "coder={coder:?}");
}

/// Checks that [enc::Decoder::decode_to_vec] keeps an existing non-empty prefix.
///
/// # Note
/// - It must keep the prefix on success and on failure.
fn check_decode_to_vec(coder: &dyn Coder, data: &[u8], decoded: &Result<Vec<u8>, Error>) {
    let mut vec: Vec<u8> = PREFIX.to_vec();
    let result: Result<usize, Error> = coder.decode_to_vec(data, &mut vec);
    match (decoded, result) {
        (Ok(decoded), Ok(len)) => {
            assert_eq!(len, decoded.len(), "coder={coder:?}");
            assert_eq!(&vec[..PREFIX.len()], PREFIX, "coder={coder:?}");
            assert_eq!(&vec[PREFIX.len()..], decoded.as_slice(), "coder={coder:?}");
        }
        (Err(_), Err(_)) => {
            assert_eq!(vec, PREFIX, "coder={coder:?}");
        }
        (decoded, result) => panic!("coder={coder:?} decoded={decoded:?} result={result:?}"),
    }
}

/// Checks that [Validated] decodes valid data and rejects invalid data.
fn check_validated_decode(
    coder: &dyn Coder,
    data: &[u8],
    valid: bool,
    decoded: &Result<Vec<u8>, Error>,
) {
    if valid {
        let decoded: &[u8] = decoded.as_ref().expect("the data is valid");
        check_validated_valid(coder, data, decoded);
    } else {
        let target_len: usize = decoded.as_ref().map_or(16, Vec::len);
        check_validated_invalid(coder, data, target_len);
    }
}

/// Checks that [Validated] decodes valid data into slice and vec targets.
fn check_validated_valid(coder: &dyn Coder, data: &[u8], decoded: &[u8]) {
    let validated: Validated<&dyn Coder> = Validated::new(coder);
    let mut target: Vec<u8> = guarded_target(decoded.len());
    let result: Result<usize, Error> = validated.decode_to_slice(data, &mut target);
    assert!(
        matches!(result, Ok(len) if len == decoded.len() && &target[..len] == decoded),
        "coder={coder:?} result={result:?}"
    );
    check_guard(coder, &target, decoded.len());

    let mut vec: Vec<u8> = PREFIX.to_vec();
    let result: Result<usize, Error> = validated.decode_to_vec(data, &mut vec);
    let vec_ok: bool = matches!(result, Ok(len) if len == decoded.len())
        && &vec[..PREFIX.len()] == PREFIX
        && &vec[PREFIX.len()..] == decoded;
    assert!(vec_ok, "coder={coder:?} result={result:?}");
}

/// Checks that [Validated] rejects invalid data without writing to slice or vec targets.
fn check_validated_invalid(coder: &dyn Coder, data: &[u8], target_len: usize) {
    let validated: Validated<&dyn Coder> = Validated::new(coder);
    let mut target: Vec<u8> = guarded_target(target_len);
    let result: Result<usize, Error> = validated.decode_to_slice(data, &mut target);
    assert!(
        matches!(result, Err(Error::InvalidEncodedData(_))),
        "coder={coder:?} result={result:?}"
    );
    let untouched: bool = target.iter().all(|b: &u8| *b == GUARD);
    assert!(
        untouched,
        "coder={coder:?} Validated wrote to target on invalid data"
    );

    let mut vec: Vec<u8> = PREFIX.to_vec();
    let result: Result<usize, Error> = validated.decode_to_vec(data, &mut vec);
    let rejected: bool = matches!(result, Err(Error::InvalidEncodedData(_)));
    assert!(rejected, "coder={coder:?} result={result:?}");
    assert_eq!(vec, PREFIX, "coder={coder:?}");
}

/// Checks that [enc::Decoder::decode_to_slice] matches the decoded data.
///
/// # Note
/// - The target has guard bytes after the length from [enc::Decoder::decoded_len].
fn check_decode_to_slice(coder: &dyn Coder, data: &[u8], decoded: &Result<Vec<u8>, Error>) {
    let Ok(max_len): Result<usize, Error> = coder.decoded_len(data) else {
        assert!(decoded.is_err(), "coder={coder:?}");
        return;
    };
    let mut target: Vec<u8> = guarded_target(max_len);
    let result: Result<usize, Error> = coder.decode_to_slice(data, &mut target);
    match (decoded, result) {
        (Ok(decoded), Ok(len)) => assert_eq!(target[..len], *decoded, "coder={coder:?}"),
        (Err(_), Err(_)) => {}
        (decoded, result) => panic!("coder={coder:?} decoded={decoded:?} result={result:?}"),
    }
    check_guard(coder, &target, max_len);
    if let Ok(decoded) = decoded {
        check_decode_to_exact_slice(coder, data, decoded);
    }
}

/// Checks that [enc::Decoder::decode_to_slice] writes into a target of the exact length.
///
/// # Note
/// - A target that is 1 byte shorter fails.
fn check_decode_to_exact_slice(coder: &dyn Coder, data: &[u8], decoded: &[u8]) {
    let mut exact: Vec<u8> = vec![GUARD; decoded.len()];
    let result: Result<usize, Error> = coder.decode_to_slice(data, &mut exact);
    assert!(
        matches!(result, Ok(len) if len == decoded.len() && exact == decoded),
        "coder={coder:?} result={result:?}"
    );
    if let Some(len) = decoded.len().checked_sub(1) {
        let result: Result<usize, Error> = coder.decode_to_slice(data, &mut exact[..len]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "coder={coder:?} result={result:?}"
        );
    }
}
