use crate::{Coder, check_serde_decode, check_serde_encode};
use core::any::Any;
use enc::base_85::Base85;
use enc::bech32::{Bech32Values, Segwit};
use enc::{Error, Validated};

/// Checks that the `coder` encodes the `data` as canonical data that decodes back to the `data`.
pub fn check_encode(coder: &dyn Coder, data: &[u8]) {
    if (coder as &dyn Any).is::<Bech32Values<'static>>() {
        check_bech32_regroup(data);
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
    assert!(coder.is_valid(encoded), "coder={coder:?}");
    assert!(coder.is_canonical(encoded), "coder={coder:?}");
    assert!(coder.validate(encoded).is_ok(), "coder={coder:?}");
    assert!(coder.validate_canonical(encoded).is_ok(), "coder={coder:?}");
    match coder.decode_as_vec(encoded) {
        Ok(decoded) => assert_eq!(decoded, expected_decoded, "coder={coder:?}"),
        Err(error) => panic!("coder={coder:?} error={error:?}"),
    }
    match Validated::new(coder).decode_as_vec(encoded) {
        Ok(decoded) => assert_eq!(decoded, expected_decoded, "coder={coder:?}"),
        Err(error) => panic!("coder={coder:?} error={error:?}"),
    }
    check_serde_encode(coder, data, &encoded_str, &expected_decoded);
}

/// Checks `Bech32Values` 5-bit regrouping slice and vec helpers.
fn check_bech32_regroup(data: &[u8]) {
    let values: Vec<u8> = Bech32Values::bytes_as_values(data);
    assert_eq!(values.len(), Bech32Values::values_len_for(data.len()));
    assert!(values.iter().all(|v| *v < 32));
    assert_eq!(Bech32Values::values_as_bytes(&values), data);

    let mut target: Vec<u8> = guarded_target(values.len());
    let written: usize = Bech32Values::bytes_to_values(data, &mut target).unwrap();
    assert_eq!(written, values.len());
    assert_eq!(&target[..written], values.as_slice());
    check_guard_raw(&target, values.len());
    let mut exact: Vec<u8> = vec![GUARD; values.len()];
    let written: usize = Bech32Values::bytes_to_values(data, &mut exact).unwrap();
    assert_eq!(written, values.len());
    assert_eq!(exact, values);
    if let Some(short) = values.len().checked_sub(1) {
        assert!(matches!(
            Bech32Values::bytes_to_values(data, &mut target[..short]),
            Err(Error::InsufficientTargetSpace)
        ));
    }

    let bytes: Vec<u8> = Bech32Values::values_as_bytes(data);
    assert_eq!(bytes.len(), Bech32Values::bytes_len_for(data.len()));
    let mut byte_target: Vec<u8> = guarded_target(bytes.len());
    let written: usize = Bech32Values::values_to_bytes(data, &mut byte_target).unwrap();
    assert_eq!(written, bytes.len());
    assert_eq!(&byte_target[..written], bytes.as_slice());
    check_guard_raw(&byte_target, bytes.len());
    let mut exact_bytes: Vec<u8> = vec![GUARD; bytes.len()];
    let written: usize = Bech32Values::values_to_bytes(data, &mut exact_bytes).unwrap();
    assert_eq!(written, bytes.len());
    assert_eq!(exact_bytes, bytes);
    if let Some(short) = bytes.len().checked_sub(1) {
        assert!(matches!(
            Bech32Values::values_to_bytes(data, &mut byte_target[..short]),
            Err(Error::InsufficientTargetSpace)
        ));
    }
}

/// Gets the data the `coder` takes from the fuzz `data`.
///
/// # Note
/// - It's 5-bit values for `Bech32Values`.
/// - It's a valid segwit address for `Segwit`.
/// - It's the `data` itself for other coders.
pub fn coder_input(coder: &dyn Coder, data: &[u8]) -> Vec<u8> {
    let any: &dyn Any = coder;
    if any.is::<Bech32Values<'static>>() {
        data.iter().map(|b| b & 31).collect()
    } else if let Some(segwit) = any.downcast_ref::<Segwit<'static>>() {
        segwit_input_for(segwit, data)
    } else {
        data.to_vec()
    }
}

/// Gets a valid segwit version and program from the fuzz `data` for `Segwit::BITCOIN`.
pub fn segwit_input(data: &[u8]) -> Vec<u8> {
    segwit_input_for(&Segwit::BITCOIN, data)
}

/// Gets a valid segwit version and program for the `segwit` from the fuzz `data`.
///
/// The address fits within 90 chars.
fn segwit_input_for(segwit: &Segwit<'_>, data: &[u8]) -> Vec<u8> {
    let max_program_chars: usize = 90 - segwit.hrp().len() - 8;
    let max_program_bytes: usize = (max_program_chars * 5 / 8).min(40);
    let version: u8 = if max_program_bytes < 20 {
        1 + data.first().map_or(0, |v| v % 16)
    } else {
        data.first().map_or(0, |v| v % 17)
    };
    let program: &[u8] = data.get(1..).unwrap_or_default();
    let len: usize = match version {
        0 if max_program_bytes < 32 || program.len() <= 20 => 20,
        0 => 32,
        _ => program.len().clamp(2, max_program_bytes),
    };
    let mut input: Vec<u8> = vec![version];
    input.extend(
        program
            .iter()
            .copied()
            .chain(core::iter::repeat(0))
            .take(len),
    );
    input
}

/// Gets the data the `coder` decodes from the encoding of the `data`.
///
/// It's the `data` itself, except for Z85.
///
/// # Note
/// - Z85 pads a short last block with zeros, and it decodes the zeros.
fn round_trip(coder: &dyn Coder, data: &[u8]) -> Vec<u8> {
    let mut decoded: Vec<u8> = data.to_vec();
    if (coder as &dyn Any).downcast_ref::<Base85>() == Some(&Base85::Z85) {
        decoded.resize(data.len().next_multiple_of(4), 0);
    }
    decoded
}

/// The byte that fills a target, to catch writes past the length the coder gives for it.
const GUARD: u8 = 0xA5;

/// The non-empty prefix used to test appending helpers.
const PREFIX: &[u8] = b"prefix:";

/// Creates a target of the `len`, followed by guard bytes.
fn guarded_target(len: usize) -> Vec<u8> {
    vec![GUARD; len + 64]
}

/// Checks that the guard bytes after the `len` of the `target` were not written.
fn check_guard(coder: &dyn Coder, target: &[u8], len: usize) {
    assert!(
        target[len..].iter().all(|b| *b == GUARD),
        "coder={coder:?} wrote past the length of {len}"
    );
}

/// Checks that the guard bytes after the `len` of the `target` were not written.
fn check_guard_raw(target: &[u8], len: usize) {
    assert!(
        target[len..].iter().all(|b| *b == GUARD),
        "wrote past the length of {len}"
    );
}

/// Checks `encode_to_vec` and `encode_to_string` preserve an existing non-empty prefix.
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

/// Checks that `encode_to_slice` writes the `encoded` data.
///
/// # Note
/// - The targets are of the `encoded_len` and of the exact length.
/// - A shorter target fails.
fn check_encode_to_slice(coder: &dyn Coder, data: &[u8], encoded: &[u8]) {
    let max_len: usize = coder.encoded_len(data);
    let mut target: Vec<u8> = guarded_target(max_len);
    let result: Result<usize, Error> = coder.encode_to_slice(data, &mut target);
    assert!(
        matches!(result, Ok(len) if target[..len] == *encoded),
        "coder={coder:?} result={result:?}"
    );
    check_guard(coder, &target, max_len);

    // Also test an exact-length slice with no extra slack.
    let mut exact: Vec<u8> = vec![GUARD; encoded.len()];
    let result: Result<usize, Error> = coder.encode_to_slice(data, &mut exact);
    assert!(
        matches!(result, Ok(len) if len == encoded.len() && exact == encoded),
        "coder={coder:?} result={result:?}"
    );

    if let Some(len) = encoded.len().checked_sub(1) {
        let result: Result<usize, Error> = coder.encode_to_slice(data, &mut target[..len]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "coder={coder:?} result={result:?}"
        );
    }
}

/// Checks that the `coder` decodes and validates any `data` consistently.
///
/// # Note
/// - Decoding never panics, and it only fails on data that is not valid.
/// - Valid data is canonical if and only if re-encoding its decoded bytes yields the same bytes.
pub fn check_decode(coder: &dyn Coder, data: &[u8]) {
    let valid: bool = coder.is_valid(data);
    let canonical: bool = coder.is_canonical(data);
    assert!(valid || !canonical, "coder={coder:?}");
    let val_error: Option<Error> = check_validate(coder, data, coder.validate(data), valid);
    let canon_error: Option<Error> =
        check_validate(coder, data, coder.validate_canonical(data), canonical);
    if !valid {
        let (val_error, canon_error): (Error, Error) = (val_error.unwrap(), canon_error.unwrap());
        assert_eq!(val_error.index(), canon_error.index(), "coder={coder:?}");
        assert_eq!(
            val_error.to_string(),
            canon_error.to_string(),
            "coder={coder:?}"
        );
    }
    let decoded: Result<Vec<u8>, Error> = coder.decode_as_vec(data);
    check_decode_to_slice(coder, data, &decoded);
    check_decode_to_vec(coder, data, &decoded);
    check_validated_decode(coder, data, valid, &decoded);
    match &decoded {
        Ok(decoded) => {
            if valid {
                assert_eq!(
                    coder.encode_as_vec(decoded) == data,
                    canonical,
                    "coder={coder:?}"
                );
            }
            check_serde_decode(coder, data, valid, decoded);
        }
        Err(error) => {
            assert!(!valid, "coder={coder:?} error={error:?}");
            check_serde_decode(coder, data, false, &[]);
        }
    }
}

/// Checks that the `result` of `validate` or `validate_canonical` agrees with `ok`.
///
/// An error must be well-formed.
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
            assert!(
                !ok && matches!(error, Error::InvalidEncodedData(_)) && error.message().is_some(),
                "coder={coder:?} error={error:?}"
            );
            assert!(
                error.index().is_none_or(|i| i < data.len()),
                "coder={coder:?} error={error:?} len={}",
                data.len()
            );
            assert!(!error.to_string().is_empty(), "coder={coder:?}");
            Some(error)
        }
    }
}

/// Checks `decode_to_vec` preserves an existing non-empty prefix on both success and failure.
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

/// Checks `Validated` rejects invalid data without writing to slice or vec targets.
fn check_validated_decode(
    coder: &dyn Coder,
    data: &[u8],
    valid: bool,
    decoded: &Result<Vec<u8>, Error>,
) {
    let validated: Validated<&dyn Coder> = Validated::new(coder);
    let target_len: usize = decoded.as_ref().map_or(16, Vec::len);
    let mut target: Vec<u8> = guarded_target(target_len);
    let slice_result: Result<usize, Error> = validated.decode_to_slice(data, &mut target);

    let mut vec: Vec<u8> = PREFIX.to_vec();
    let vec_result: Result<usize, Error> = validated.decode_to_vec(data, &mut vec);

    if valid {
        let decoded: &[u8] = decoded.as_ref().unwrap();
        assert!(
            matches!(slice_result, Ok(len) if len == decoded.len() && &target[..len] == decoded),
            "coder={coder:?} result={slice_result:?}"
        );
        check_guard(coder, &target, target_len);
        let vec_ok: bool = matches!(vec_result, Ok(len) if len == decoded.len())
            && &vec[..PREFIX.len()] == PREFIX
            && &vec[PREFIX.len()..] == decoded;
        assert!(vec_ok, "coder={coder:?} result={vec_result:?}");
    } else {
        assert!(
            matches!(slice_result, Err(Error::InvalidEncodedData(_))),
            "coder={coder:?} result={slice_result:?}"
        );
        assert!(
            target.iter().all(|b| *b == GUARD),
            "coder={coder:?} Validated wrote to target on invalid data"
        );
        assert!(
            matches!(vec_result, Err(Error::InvalidEncodedData(_))),
            "coder={coder:?} result={vec_result:?}"
        );
        assert_eq!(vec, PREFIX, "coder={coder:?}");
    }
}

/// Checks that `decode_to_slice` matches the `decoded` data.
///
/// # Note
/// - The targets are of the `decoded_len` and of the exact length.
/// - A shorter target fails.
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
        let mut exact: Vec<u8> = vec![GUARD; decoded.len()];
        let result: Result<usize, Error> = coder.decode_to_slice(data, &mut exact);
        assert!(
            matches!(result, Ok(len) if len == decoded.len() && exact == *decoded),
            "coder={coder:?} result={result:?}"
        );
        if let Some(len) = decoded.len().checked_sub(1) {
            let result: Result<usize, Error> = coder.decode_to_slice(data, &mut target[..len]);
            assert!(
                matches!(result, Err(Error::InsufficientTargetSpace)),
                "coder={coder:?} result={result:?}"
            );
        }
    }
}
