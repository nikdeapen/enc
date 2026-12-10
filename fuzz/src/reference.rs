use crate::Coder;
use base64::Engine;
use base64::engine::GeneralPurpose;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bech32::primitives::decode::CheckedHrpstring;
use bech32::{Fe32, Hrp};
use data_encoding::{BASE32, BASE32_NOPAD, BASE32HEX, BASE32HEX_NOPAD, Encoding, Specification};
use enc::Case;
use enc::base_32::{Alphabet, Base32};
use enc::base_36::Base36;
use enc::base_45::Base45;
use enc::base_58::Base58;
use enc::base_62::Base62;
use enc::base_64::Base64;
use enc::base_85::Base85;
use enc::bech32::{Bech32, Segwit, Variant};
use enc::hex::Hex;
use enc::percent::Percent;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode, percent_encode};
use std::sync::LazyLock;

/// The data a reference crate accepts.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
enum Accepts {
    /// Exactly the valid data.
    Valid,

    /// Exactly the canonical data.
    Canonical,

    /// The valid data & some invalid data, like `base45` with a last pair over 255, which it truncates to a byte.
    MoreThanValid,

    /// The canonical data & some other data, like `data-encoding` with padded blocks that are concatenated.
    MoreThanCanonical,
}

/// The Crockford chars.
const CROCKFORD_CHARS: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The z-base-32 chars.
const Z_BASE_32_CHARS: &str = "ybndrfg8ejkmcpqxot1uwisza345h769";

/// Crockford's base-32 of `data-encoding`, which decodes only canonical data.
static CROCKFORD_STRICT: LazyLock<Encoding> =
    LazyLock::new(|| base_32(CROCKFORD_CHARS, ("", ""), "", true));

/// Crockford's base-32 of `data-encoding`, which decodes either case, the `I`, `L` & `O` aliases & hyphens, like `is_valid`.
static CROCKFORD_LENIENT: LazyLock<Encoding> = LazyLock::new(|| {
    let translate: (&str, &str) = (
        "abcdefghjkmnpqrstvwxyzIiLlOo",
        "ABCDEFGHJKMNPQRSTVWXYZ111100",
    );
    base_32(CROCKFORD_CHARS, translate, "-", false)
});

/// The z-base-32 of `data-encoding`, which decodes only canonical data.
static Z_BASE_32_STRICT: LazyLock<Encoding> =
    LazyLock::new(|| base_32(Z_BASE_32_CHARS, ("", ""), "", true));

/// The z-base-32 of `data-encoding`, which decodes either case, like `is_valid`.
static Z_BASE_32_LENIENT: LazyLock<Encoding> = LazyLock::new(|| {
    let translate: (&str, &str) = ("YBNDRFGEJKMCPQXOTUWISZAH", "ybndrfgejkmcpqxotuwiszah");
    base_32(Z_BASE_32_CHARS, translate, "", false)
});

/// Creates an unpadded base-32 encoding of `data-encoding` with the `chars`.
///
/// It decodes the `translate` chars as the chars they map to, skips the `ignore` chars & checks the unused bits if `strict`.
fn base_32(chars: &str, translate: (&str, &str), ignore: &str, strict: bool) -> Encoding {
    let mut spec: Specification = Specification::new();
    spec.symbols.push_str(chars);
    spec.translate.from.push_str(translate.0);
    spec.translate.to.push_str(translate.1);
    spec.ignore.push_str(ignore);
    spec.check_trailing_bits = strict;
    spec.encoding().unwrap()
}

/// The base-36 chars of `base-x`.
const BASE_36: &str = "0123456789abcdefghijklmnopqrstuvwxyz";

/// The standard base-62 chars of `base-x`.
const BASE_62: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// The inverted base-62 chars of `base-x`.
const BASE_62_INVERTED: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// The set of `percent-encoding` that matches `Percent::UNRESERVED`.
const UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Gets the base-32 configs with the `data-encoding` configs that match them & the data those accept.
fn base_32_pairs() -> [(Base32, Encoding, Accepts); 8] {
    let no_padding = |alphabet: Alphabet| Base32::new(alphabet, Case::Upper, None).unwrap();
    [
        (Base32::STANDARD, BASE32, Accepts::MoreThanCanonical),
        (Base32::HEX, BASE32HEX, Accepts::MoreThanCanonical),
        (
            no_padding(Alphabet::Standard),
            BASE32_NOPAD,
            Accepts::Canonical,
        ),
        (
            no_padding(Alphabet::Hex),
            BASE32HEX_NOPAD,
            Accepts::Canonical,
        ),
        (
            Base32::CROCKFORD,
            CROCKFORD_STRICT.clone(),
            Accepts::Canonical,
        ),
        (Base32::CROCKFORD, CROCKFORD_LENIENT.clone(), Accepts::Valid),
        (
            Base32::Z_BASE_32,
            Z_BASE_32_STRICT.clone(),
            Accepts::Canonical,
        ),
        (Base32::Z_BASE_32, Z_BASE_32_LENIENT.clone(), Accepts::Valid),
    ]
}

/// Gets the base-58 configs with the `bs58` alphabets that match them.
fn base_58_pairs() -> [(Base58, &'static bs58::Alphabet); 3] {
    [
        (Base58::BITCOIN, bs58::Alphabet::BITCOIN),
        (Base58::RIPPLE, bs58::Alphabet::RIPPLE),
        (Base58::FLICKR, bs58::Alphabet::FLICKR),
    ]
}

/// Gets the base-62 configs with the `base-x` chars that match them.
fn base_62_pairs() -> [(Base62, &'static str); 2] {
    [
        (Base62::STANDARD, BASE_62),
        (Base62::INVERTED, BASE_62_INVERTED),
    ]
}

/// Gets the base-64 configs with the `base64` engines that match them.
fn base_64_pairs() -> [(Base64, &'static GeneralPurpose); 2] {
    [
        (Base64::STANDARD, &STANDARD),
        (Base64::URL_SAFE, &URL_SAFE_NO_PAD),
    ]
}

/// The longest data the `bech32` crate codes, which is as long as its checksums detect errors in.
const BECH32_CODE_LENGTH: usize = 1023;

/// Gets the bech32 configs that are compared with the `bech32` crate.
fn bech32_configs() -> [Bech32<'static>; 2] {
    [
        Bech32::new("npub", Variant::Bech32, Case::Lower).unwrap(),
        Bech32::new("bc", Variant::Bech32m, Case::Lower).unwrap(),
    ]
}

/// Checks that the `data` encodes the same as with the reference crates.
pub fn check_reference_encode(data: &[u8]) {
    check_block_encode(data);
    check_radix_encode(data);
    check_percent_encode(data);
    check_bech32_encode(data);
    check_segwit_encode(data);
}

/// Checks that the segwit address of the `data` encodes the same as with the `bech32` crate.
fn check_segwit_encode(data: &[u8]) {
    let input: Vec<u8> = crate::segwit_input(data);
    let version: Fe32 = Fe32::try_from(input[0]).unwrap();
    let expected: String = bech32::segwit::encode(bech32::hrp::BC, version, &input[1..]).unwrap();
    assert_eq!(Segwit::BITCOIN.encode_as_string(&input), expected);
}

/// Checks that the `data` encodes in bech32 the same as with the `bech32` crate, when it's not too long for it.
fn check_bech32_encode(data: &[u8]) {
    for config in bech32_configs() {
        let hrp: Hrp = Hrp::parse(config.hrp()).unwrap();
        let expected: Result<String, bech32::EncodeError> = match config.variant() {
            Variant::Bech32 => bech32::encode::<bech32::Bech32>(hrp, data),
            Variant::Bech32m => bech32::encode::<bech32::Bech32m>(hrp, data),
        };
        if let Ok(expected) = expected {
            assert_eq!(config.encode_as_string(data), expected, "{config:?}");
        }
    }
}

/// Checks that the `data` encodes in hex, base-32, base-45, base-64 & base-85 the same as with the reference crates.
fn check_block_encode(data: &[u8]) {
    assert_eq!(Hex::LOWER.encode_as_string(data), hex::encode(data));
    assert_eq!(Hex::UPPER.encode_as_string(data), hex::encode_upper(data));
    for (base_32, reference, _) in base_32_pairs() {
        assert_eq!(
            base_32.encode_as_string(data),
            reference.encode(data),
            "{base_32:?}"
        );
    }
    assert_eq!(Base45.encode_as_string(data), base45::encode(data));
    for (base_64, engine) in base_64_pairs() {
        assert_eq!(
            base_64.encode_as_string(data),
            engine.encode(data),
            "{base_64:?}"
        );
    }
    if data.len().is_multiple_of(4) {
        assert_eq!(Base85::Z85.encode_as_string(data), z85::encode(data));
    }
}

/// Checks that the `data` encodes in base-36, base-58 & base-62 the same as with the reference crates.
fn check_radix_encode(data: &[u8]) {
    assert_eq!(
        Base36::LOWER.encode_as_string(data),
        base_x::encode(BASE_36, data)
    );
    for (base_58, alphabet) in base_58_pairs() {
        let expected: String = bs58::encode(data).with_alphabet(alphabet).into_string();
        assert_eq!(base_58.encode_as_string(data), expected, "{base_58:?}");
    }
    for (base_62, chars) in base_62_pairs() {
        assert_eq!(
            base_62.encode_as_string(data),
            base_x::encode(chars, data),
            "{base_62:?}"
        );
    }
}

/// Checks that the `data` percent encodes the same as with `percent-encoding` & `form_urlencoded`.
fn check_percent_encode(data: &[u8]) {
    let expected: String = percent_encode(data, UNRESERVED).to_string();
    assert_eq!(Percent::UNRESERVED.encode_as_string(data), expected);
    let expected: String = form_urlencoded::byte_serialize(data).collect();
    assert_eq!(Percent::FORM.encode_as_string(data), expected);
}

/// Checks that the `data` decodes & validates the same as with the reference crates.
///
/// # Note
/// - A reference that only accepts canonical data is checked against `is_canonical`, & the others against `is_valid`.
pub fn check_reference_decode(data: &[u8]) {
    check_block_decode(data);
    check_radix_decode(data);
    check_percent_decode(data);
    check_bech32_decode(data);
    check_segwit_decode(data);
}

/// Checks that the `data` decodes as a segwit address the same as with the `bech32` crate.
fn check_segwit_decode(data: &[u8]) {
    let reference: Option<Vec<u8>> = str::from_utf8(data)
        .ok()
        .and_then(|text| bech32::segwit::decode(text).ok())
        .filter(|(hrp, _, _)| hrp.to_lowercase() == "bc")
        .map(|(_, version, program)| [&[version.to_u8()], program.as_slice()].concat());
    check_same(&Segwit::BITCOIN, data, reference, Accepts::Valid);
}

/// Checks that the `data` decodes in bech32 the same as with the `bech32` crate, when it's not too long for it.
fn check_bech32_decode(data: &[u8]) {
    if data.len() <= BECH32_CODE_LENGTH {
        for config in bech32_configs() {
            check_same(&config, data, bech32_decode(config, data), Accepts::Valid);
        }
    }
}

/// Decodes the `data` with the `bech32` crate, with the human-readable part & the padding checked like `is_valid`.
fn bech32_decode(config: Bech32, data: &[u8]) -> Option<Vec<u8>> {
    let text: &str = str::from_utf8(data).ok()?;
    let checked: CheckedHrpstring = match config.variant() {
        Variant::Bech32 => CheckedHrpstring::new::<bech32::Bech32>(text),
        Variant::Bech32m => CheckedHrpstring::new::<bech32::Bech32m>(text),
    }
    .ok()?;
    checked.validate_segwit_padding().ok()?;
    (checked.hrp().to_lowercase() == config.hrp()).then(|| checked.byte_iter().collect())
}

/// Checks that the `data` decodes in hex, base-32, base-45, base-64 & base-85 the same as with the reference crates.
///
/// # Note
/// - The `z85` crate decodes a last group that starts with `#` as its own padding, so that data isn't compared.
fn check_block_decode(data: &[u8]) {
    check_same(&Hex::LOWER, data, hex::decode(data).ok(), Accepts::Valid);
    for (base_32, reference, accepts) in base_32_pairs() {
        check_same(&base_32, data, reference.decode(data).ok(), accepts);
    }
    check_same(
        &Base45,
        data,
        base45::decode(data).ok(),
        Accepts::MoreThanValid,
    );
    for (base_64, engine) in base_64_pairs() {
        check_same(&base_64, data, engine.decode(data).ok(), Accepts::Canonical);
    }
    let last: Option<&[u8; 5]> = data.as_chunks::<5>().0.last();
    if data.len().is_multiple_of(5) && last.is_none_or(|last| last[0] != b'#') {
        check_same(&Base85::Z85, data, z85::decode(data).ok(), Accepts::Valid);
    }
}

/// Checks that the `data` decodes in base-36, base-58 & base-62 the same as with the reference crates.
///
/// # Note
/// - The `base-x` crate only decodes text in the case of its chars, so base-36 is lowercased first.
fn check_radix_decode(data: &[u8]) {
    let text: Option<&str> = str::from_utf8(data).ok();
    let lower: Option<String> = text.map(str::to_ascii_lowercase);
    let base_36: Option<Vec<u8>> = lower.and_then(|lower| base_x::decode(BASE_36, &lower).ok());
    check_same(&Base36::LOWER, data, base_36, Accepts::Valid);
    for (base_58, alphabet) in base_58_pairs() {
        let reference: Option<Vec<u8>> = bs58::decode(data).with_alphabet(alphabet).into_vec().ok();
        check_same(&base_58, data, reference, Accepts::Valid);
    }
    for (base_62, chars) in base_62_pairs() {
        let reference: Option<Vec<u8>> = text.and_then(|text| base_x::decode(chars, text).ok());
        check_same(&base_62, data, reference, Accepts::Valid);
    }
}

/// Checks that the `coder` accepts the `data` like the `reference` does, & decodes the accepted data the same.
fn check_same(coder: &dyn Coder, data: &[u8], reference: Option<Vec<u8>>, accepts: Accepts) {
    let (accepted, exactly): (bool, bool) = match accepts {
        Accepts::Valid => (coder.is_valid(data), true),
        Accepts::Canonical => (coder.is_canonical(data), true),
        Accepts::MoreThanValid => (coder.is_valid(data), false),
        Accepts::MoreThanCanonical => (coder.is_canonical(data), false),
    };
    if exactly {
        assert_eq!(
            accepted,
            reference.is_some(),
            "coder={coder:?} reference={reference:?}"
        );
    } else {
        assert!(!accepted || reference.is_some(), "coder={coder:?}");
    }
    if accepted {
        assert_eq!(coder.decode_as_vec(data).ok(), reference, "coder={coder:?}");
    }
}

/// Checks that the `data` percent decodes the same as with `percent-encoding`, which decodes any data.
fn check_percent_decode(data: &[u8]) {
    let expected: Vec<u8> = percent_decode(data).collect();
    assert_eq!(Percent::UNRESERVED.decode_as_vec(data).ok(), Some(expected));
    let plus_as_space: Vec<u8> = data
        .iter()
        .map(|b| if *b == b'+' { b' ' } else { *b })
        .collect();
    let expected: Vec<u8> = percent_decode(&plus_as_space).collect();
    assert_eq!(Percent::FORM.decode_as_vec(data).ok(), Some(expected));
}
