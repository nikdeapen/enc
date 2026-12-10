use crate::Coder;
use core::any::Any;
use enc::Error;
use enc::base_85::Base85;
use enc::bech32::{Bech32Values, Segwit};

/// Checks that the `coder` encodes the `data` as canonical data that decodes back to the `data`.
pub fn check_encode(coder: &dyn Coder, data: &[u8]) {
    let data: Vec<u8> = input(coder, data);
    let data: &[u8] = &data;
    let encoded: String = coder.encode_as_string(data);
    let encoded: &[u8] = encoded.as_bytes();
    assert!(encoded.len() <= coder.encoded_len(data), "coder={coder:?}");
    check_encode_to_slice(coder, data, encoded);
    assert!(coder.is_valid(encoded), "coder={coder:?}");
    assert!(coder.is_canonical(encoded), "coder={coder:?}");
    match coder.decode_as_vec(encoded) {
        Ok(decoded) => assert_eq!(decoded, round_trip(coder, data), "coder={coder:?}"),
        Err(error) => panic!("coder={coder:?} error={error:?}"),
    }
}

/// Gets the data the `coder` takes from the fuzz `data`: 5-bit values for `Bech32Values`, a valid segwit address for `Segwit`, & the `data` itself for the other coders.
fn input(coder: &dyn Coder, data: &[u8]) -> Vec<u8> {
    let any: &dyn Any = coder;
    if any.is::<Bech32Values<'static>>() {
        data.iter().map(|b| b & 31).collect()
    } else if any.is::<Segwit<'static>>() {
        segwit_input(data)
    } else {
        data.to_vec()
    }
}

/// Gets a valid segwit version & program from the fuzz `data`: the first byte picks the version, & the rest is the program, cut or padded with zeros to a valid length.
pub fn segwit_input(data: &[u8]) -> Vec<u8> {
    let version: u8 = data.first().map_or(0, |v| v % 17);
    let program: &[u8] = data.get(1..).unwrap_or_default();
    let len: usize = match version {
        0 if program.len() <= 20 => 20,
        0 => 32,
        _ => program.len().clamp(2, 40),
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

/// Gets the data the `coder` decodes from the encoding of the `data`, which is the `data` except for Z85.
///
/// # Note
/// - Z85 pads a short last block with zeros, & it decodes the zeros.
fn round_trip(coder: &dyn Coder, data: &[u8]) -> Vec<u8> {
    let mut decoded: Vec<u8> = data.to_vec();
    if (coder as &dyn Any).downcast_ref::<Base85>() == Some(&Base85::Z85) {
        decoded.resize(data.len().next_multiple_of(4), 0);
    }
    decoded
}

/// The byte that fills a target, to catch writes past the length the coder gives for it.
const GUARD: u8 = 0xA5;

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

/// Checks that `encode_to_slice` writes the `encoded` data to a target of `encoded_len` without writing past it, & fails on a smaller target.
fn check_encode_to_slice(coder: &dyn Coder, data: &[u8], encoded: &[u8]) {
    let max_len: usize = coder.encoded_len(data);
    let mut target: Vec<u8> = guarded_target(max_len);
    let result: Result<usize, Error> = coder.encode_to_slice(data, &mut target);
    assert!(
        matches!(result, Ok(len) if target[..len] == *encoded),
        "coder={coder:?} result={result:?}"
    );
    check_guard(coder, &target, max_len);
    if let Some(len) = encoded.len().checked_sub(1) {
        let result: Result<usize, Error> = coder.encode_to_slice(data, &mut target[..len]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "coder={coder:?} result={result:?}"
        );
    }
}

/// Checks that the `coder` decodes & validates any `data` consistently.
///
/// # Note
/// - Decoding never panics, & it only fails on data that is not valid.
/// - Canonical data is valid, & it encodes back to the same bytes.
pub fn check_decode(coder: &dyn Coder, data: &[u8]) {
    let valid: bool = coder.is_valid(data);
    let canonical: bool = coder.is_canonical(data);
    assert!(valid || !canonical, "coder={coder:?}");
    check_validate(coder, coder.validate(data), valid);
    check_validate(coder, coder.validate_canonical(data), canonical);
    let decoded: Result<Vec<u8>, Error> = coder.decode_as_vec(data);
    check_decode_to_slice(coder, data, &decoded);
    match decoded {
        Ok(decoded) if canonical => {
            assert_eq!(coder.encode_as_vec(&decoded), data, "coder={coder:?}")
        }
        Ok(_) => {}
        Err(error) => assert!(!valid, "coder={coder:?} error={error:?}"),
    }
}

/// Checks that the `result` of `validate` or `validate_canonical` agrees with its check, which found the data `ok` or not, & that its error says why.
fn check_validate(coder: &dyn Coder, result: Result<(), Error>, ok: bool) {
    match result {
        Ok(()) => assert!(ok, "coder={coder:?}"),
        Err(error) => assert!(
            !ok && matches!(
                error,
                Error::InvalidEncodedData {
                    message: Some(_),
                    ..
                }
            ),
            "coder={coder:?} error={error:?}"
        ),
    }
}

/// Checks that `decode_to_slice` matches the `decoded` data with a target of `decoded_len` without writing past it, & fails on a smaller target.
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
    if let Ok(decoded) = decoded
        && let Some(len) = decoded.len().checked_sub(1)
    {
        let result: Result<usize, Error> = coder.decode_to_slice(data, &mut target[..len]);
        assert!(
            matches!(result, Err(Error::InsufficientTargetSpace)),
            "coder={coder:?} result={result:?}"
        );
    }
}
