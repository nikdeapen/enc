use crate::Coder;
use base64::Engine;
use base64::engine::GeneralPurpose;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bech32::primitives::decode::CheckedHrpstring;
use bech32::{ByteIterExt, Fe32, Fe32IterExt, Hrp};
use core::any::Any;
use data_encoding::{BASE32, BASE32_NOPAD, BASE32HEX, BASE32HEX_NOPAD, Encoding, Specification};
use enc::Case;
use enc::base_32::{Alphabet, Base32};
use enc::base_36::Base36;
use enc::base_45::Base45;
use enc::base_58::Base58;
use enc::base_62::Base62;
use enc::base_64::Base64;
use enc::base_85::Base85;
use enc::bech32::{Bech32, Bech32Values, Segwit, Variant};
use enc::hex::Hex;
use enc::percent::Percent;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode, percent_encode};
use std::sync::LazyLock;

/// The Crockford chars.
const CROCKFORD_CHARS: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The z-base-32 chars.
const Z_BASE_32_CHARS: &str = "ybndrfg8ejkmcpqxot1uwisza345h769";

/// The strict Crockford base-32 of `data-encoding`. It only decodes canonical data.
static CROCKFORD_STRICT: LazyLock<Encoding> =
    LazyLock::new(|| base_32(CROCKFORD_CHARS, ("", ""), "", true));

/// The lenient Crockford base-32 of `data-encoding`.
///
/// # Note
/// - It decodes the data that [Base32::is_valid] accepts. That includes either case, the `I`, `L`
///   and `O` aliases and hyphens.
static CROCKFORD_LENIENT: LazyLock<Encoding> = LazyLock::new(|| {
    let translate: (&str, &str) = (
        "abcdefghjkmnpqrstvwxyzIiLlOo",
        "ABCDEFGHJKMNPQRSTVWXYZ111100",
    );
    base_32(CROCKFORD_CHARS, translate, "-", false)
});

/// The strict z-base-32 of `data-encoding`. It only decodes canonical data.
static Z_BASE_32_STRICT: LazyLock<Encoding> =
    LazyLock::new(|| base_32(Z_BASE_32_CHARS, ("", ""), "", true));

/// The lenient z-base-32 of `data-encoding`.
///
/// # Note
/// - It decodes the data that [Base32::is_valid] accepts. That includes either case.
static Z_BASE_32_LENIENT: LazyLock<Encoding> = LazyLock::new(|| {
    let translate: (&str, &str) = ("YBNDRFGEJKMCPQXOTUWISZAH", "ybndrfgejkmcpqxotuwiszah");
    base_32(Z_BASE_32_CHARS, translate, "", false)
});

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

/// Cached base-32 configs, the `data-encoding` configs that match them and the data those accept.
static BASE_32_PAIRS: LazyLock<[(Base32, Encoding, Accepts); 8]> = LazyLock::new(|| {
    let no_padding =
        |alphabet: Alphabet| Base32::new(alphabet, Case::Upper, None).expect("the config is valid");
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
});

/// The longest data the `bech32` crate codes.
///
/// # Note
/// - Its checksums detect errors in data of up to this length.
const BECH32_CODE_LENGTH: usize = 1023;

/// The data a reference crate accepts.
#[must_use]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
enum Accepts {
    /// Exactly the valid data.
    Valid,

    /// Exactly the canonical data.
    Canonical,

    /// The valid data and some invalid data.
    ///
    /// # Note
    /// - `base45` also decodes a last pair over 255. It truncates that pair to a byte.
    MoreThanValid,

    /// The canonical data and some other data.
    ///
    /// # Note
    /// - `data-encoding` also decodes padded blocks that are concatenated.
    MoreThanCanonical,
}

/// Creates an unpadded base-32 [Encoding] of `data-encoding`.
///
/// # Note
/// - It decodes the `translate` chars as the chars they map to.
/// - It skips the `ignore` chars.
/// - It checks the unused bits if `strict`.
fn base_32(chars: &str, translate: (&str, &str), ignore: &str, strict: bool) -> Encoding {
    let mut spec: Specification = Specification::new();
    spec.symbols.push_str(chars);
    spec.translate.from.push_str(translate.0);
    spec.translate.to.push_str(translate.1);
    spec.ignore.push_str(ignore);
    spec.check_trailing_bits = strict;
    spec.encoding().expect("the spec is valid")
}

/// Gets the base-32 configs, the `data-encoding` configs that match them and the data those accept.
fn base_32_pairs() -> &'static [(Base32, Encoding, Accepts)] {
    BASE_32_PAIRS.as_slice()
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

/// Gets the bech32 configs that are compared with the `bech32` crate.
fn bech32_configs() -> [Bech32<'static>; 2] {
    [
        Bech32::new("npub", Variant::Bech32, Case::Lower).expect("the config is valid"),
        Bech32::new("bc", Variant::Bech32m, Case::Lower).expect("the config is valid"),
    ]
}

/// Gets the bech32 values configs that are compared with the `bech32` crate.
fn bech32_values_configs() -> [Bech32Values<'static>; 2] {
    [
        Bech32Values::new("lnbc", Variant::Bech32, Case::Lower).expect("the config is valid"),
        Bech32Values::new("a", Variant::Bech32m, Case::Lower).expect("the config is valid"),
    ]
}

/// Checks that the data encodes the same as with the reference crates.
pub fn check_reference_encode(data: &[u8]) {
    check_block_encode(data);
    check_radix_encode(data);
    check_percent_encode(data);
    check_bech32_encode(data);
    check_bech32_values_encode(data);
    check_segwit_encode(data);
}

/// Checks that [Bech32Values] encoding and 5-bit regrouping match the `bech32` crate.
fn check_bech32_values_encode(data: &[u8]) {
    let values: Vec<u8> = data.iter().map(|b: &u8| b & 31).collect();
    for config in bech32_values_configs() {
        check_bech32_regroup(config, data, &values);
        let hrp: Hrp = Hrp::parse(config.hrp()).expect("the human-readable part is valid");
        let fes = values
            .iter()
            .map(|v: &u8| Fe32::try_from(*v).expect("the value has 5 bits"));
        let expected: String = match config.variant() {
            Variant::Bech32 => fes.with_checksum::<bech32::Bech32>(&hrp).chars().collect(),
            Variant::Bech32m => fes.with_checksum::<bech32::Bech32m>(&hrp).chars().collect(),
        };
        assert_eq!(config.encode_as_string(&values), expected, "{config:?}");
    }
}

/// Checks that the 5-bit regrouping of [Bech32Values] matches the `bech32` crate.
///
/// # Note
/// - The bytes of the `data` are regrouped as 5-bit values.
/// - The 5-bit `values` are regrouped as bytes.
fn check_bech32_regroup(config: Bech32Values, data: &[u8], values: &[u8]) {
    let expected_values: Vec<u8> = data
        .iter()
        .copied()
        .bytes_to_fes()
        .map(Fe32::to_u8)
        .collect();
    assert_eq!(config.bytes_as_values(data), expected_values, "{config:?}");

    let expected_bytes: Vec<u8> = values
        .iter()
        .map(|v: &u8| Fe32::try_from(*v).expect("the value has 5 bits"))
        .fes_to_bytes()
        .collect();
    assert_eq!(config.values_as_bytes(values), expected_bytes, "{config:?}");
}

/// Checks that the segwit address of the data encodes the same as with the `bech32` crate.
fn check_segwit_encode(data: &[u8]) {
    let input: Vec<u8> = crate::segwit_input(data);
    let version: Fe32 = Fe32::try_from(input[0]).expect("the value has 5 bits");
    let expected: String = bech32::segwit::encode(bech32::hrp::BC, version, &input[1..])
        .expect("the program is valid");
    assert_eq!(Segwit::BITCOIN.encode_as_string(&input), expected);
}

/// Checks that the data encodes in bech32 the same as with the `bech32` crate.
///
/// # Note
/// - Data that is too long for the crate is skipped.
fn check_bech32_encode(data: &[u8]) {
    for config in bech32_configs() {
        let hrp: Hrp = Hrp::parse(config.hrp()).expect("the human-readable part is valid");
        let expected: Result<String, bech32::EncodeError> = match config.variant() {
            Variant::Bech32 => bech32::encode::<bech32::Bech32>(hrp, data),
            Variant::Bech32m => bech32::encode::<bech32::Bech32m>(hrp, data),
        };
        if let Ok(expected) = expected {
            assert_eq!(config.encode_as_string(data), expected, "{config:?}");
        }
    }
}

/// Checks that the data encodes in the block formats the same as with the reference crates.
///
/// # Note
/// - The block formats are hex, base-32, base-45, base-64 and base-85.
fn check_block_encode(data: &[u8]) {
    assert_eq!(Hex::LOWER.encode_as_string(data), hex::encode(data));
    assert_eq!(Hex::UPPER.encode_as_string(data), hex::encode_upper(data));
    check_base_32_encode(data);
    assert_eq!(Base45.encode_as_string(data), base45::encode(data));
    check_base_64_encode(data);
    if data.len().is_multiple_of(4) {
        assert_eq!(Base85::Z85.encode_as_string(data), z85::encode(data));
    }
}

/// Checks that the data encodes in base-32 the same as with `data-encoding`.
fn check_base_32_encode(data: &[u8]) {
    for (base_32, reference, _) in base_32_pairs() {
        assert_eq!(
            base_32.encode_as_string(data),
            reference.encode(data),
            "{base_32:?}"
        );
    }
}

/// Checks that the data encodes in base-64 the same as with `base64`.
fn check_base_64_encode(data: &[u8]) {
    for (base_64, engine) in base_64_pairs() {
        assert_eq!(
            base_64.encode_as_string(data),
            engine.encode(data),
            "{base_64:?}"
        );
    }
}

/// Checks that the data encodes in the radix formats the same as with the reference crates.
///
/// # Note
/// - The radix formats are base-36, base-58 and base-62.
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

/// Checks that the data percent encodes like `percent-encoding` and `form_urlencoded`.
fn check_percent_encode(data: &[u8]) {
    let expected: String = percent_encode(data, UNRESERVED).to_string();
    assert_eq!(Percent::UNRESERVED.encode_as_string(data), expected);
    let expected: String = form_urlencoded::byte_serialize(data).collect();
    assert_eq!(Percent::FORM.encode_as_string(data), expected);
}

/// Checks that the data decodes and validates the same as with the reference crates.
///
/// # Note
/// - A reference for canonical data is compared with [enc::Validator::is_canonical].
/// - A reference for all valid data is compared with [enc::Validator::is_valid].
pub fn check_reference_decode(data: &[u8]) {
    check_block_decode(data);
    check_radix_decode(data);
    check_percent_decode(data);
    check_bech32_decode(data);
    check_bech32_values_decode(data);
    check_segwit_decode(data);
}

/// Checks the data against only the reference decoders that match the coder.
pub fn check_reference_decode_for(coder: &dyn Coder, data: &[u8]) {
    let any: &dyn Any = coder;
    if any.is::<Hex>() {
        check_same(&Hex::LOWER, data, hex::decode(data).ok(), Accepts::Valid);
    } else if let Some(base_32) = any.downcast_ref::<Base32>() {
        check_base_32_decode_for(base_32, data);
    } else if any.is::<Base36>() {
        check_base_36_decode(data);
    } else if any.is::<Base45>() {
        check_base_45_decode(data);
    } else if let Some(base_58) = any.downcast_ref::<Base58>() {
        check_base_58_decode_for(base_58, data);
    } else if let Some(base_62) = any.downcast_ref::<Base62>() {
        check_base_62_decode_for(base_62, data);
    } else if let Some(base_64) = any.downcast_ref::<Base64>() {
        check_base_64_decode_for(base_64, data);
    } else if any.downcast_ref::<Base85>() == Some(&Base85::Z85) {
        check_z85_decode(data);
    } else if let Some(bech_32) = any.downcast_ref::<Bech32<'static>>() {
        check_bech32_decode_for(bech_32, data);
    } else if let Some(values) = any.downcast_ref::<Bech32Values<'static>>() {
        check_bech32_values_decode_for(values, data);
    } else if any.downcast_ref::<Segwit<'static>>() == Some(&Segwit::BITCOIN) {
        check_segwit_decode(data);
    } else if any.downcast_ref::<Percent>() == Some(&Percent::UNRESERVED) {
        check_unreserved_decode(data);
    } else if any.downcast_ref::<Percent>() == Some(&Percent::FORM) {
        check_form_decode(data);
    }
}

/// Checks that the data decodes like the `data-encoding` configs that match the base-32 config.
fn check_base_32_decode_for(base_32: &Base32, data: &[u8]) {
    for (config, reference, accepts) in base_32_pairs() {
        if config == base_32 {
            check_same(config, data, reference.decode(data).ok(), *accepts);
        }
    }
}

/// Checks that the data decodes in base-36 the same as with `base-x`.
///
/// # Note
/// - The `base-x` crate only decodes text in the case of its chars. So the text is lowercased.
fn check_base_36_decode(data: &[u8]) {
    let lower: Option<String> = str::from_utf8(data).ok().map(str::to_ascii_lowercase);
    let base_36: Option<Vec<u8>> =
        lower.and_then(|lower: String| base_x::decode(BASE_36, &lower).ok());
    check_same(&Base36::LOWER, data, base_36, Accepts::Valid);
}

/// Checks that the data decodes in base-45 the same as with `base45`.
fn check_base_45_decode(data: &[u8]) {
    check_same(
        &Base45,
        data,
        base45::decode(data).ok(),
        Accepts::MoreThanValid,
    );
}

/// Checks that the data decodes like the `bs58` alphabet that matches the config.
fn check_base_58_decode_for(base_58: &Base58, data: &[u8]) {
    for (config, alphabet) in base_58_pairs() {
        if config == *base_58 {
            let reference: Option<Vec<u8>> =
                bs58::decode(data).with_alphabet(alphabet).into_vec().ok();
            check_same(&config, data, reference, Accepts::Valid);
        }
    }
}

/// Checks that the data decodes like the `base-x` chars that match the config.
fn check_base_62_decode_for(base_62: &Base62, data: &[u8]) {
    let text: Option<&str> = str::from_utf8(data).ok();
    for (config, chars) in base_62_pairs() {
        if config == *base_62 {
            let reference: Option<Vec<u8>> =
                text.and_then(|text: &str| base_x::decode(chars, text).ok());
            check_same(&config, data, reference, Accepts::Valid);
        }
    }
}

/// Checks that the data decodes like the `base64` engine that matches the config.
fn check_base_64_decode_for(base_64: &Base64, data: &[u8]) {
    for (config, engine) in base_64_pairs() {
        if config == *base_64 {
            check_same(&config, data, engine.decode(data).ok(), Accepts::Canonical);
        }
    }
}

/// Checks that the data decodes in Z85 the same as with `z85`.
///
/// # Note
/// - The `z85` crate decodes a last group that starts with `#` as its own padding. That data isn't
///   compared.
fn check_z85_decode(data: &[u8]) {
    let last: Option<&[u8; 5]> = data.as_chunks::<5>().0.last();
    if data.len().is_multiple_of(5) && last.is_none_or(|last: &[u8; 5]| last[0] != b'#') {
        check_same(&Base85::Z85, data, z85::decode(data).ok(), Accepts::Valid);
    }
}

/// Checks that the data decodes in the bech32 of the config the same as with `bech32`.
///
/// # Note
/// - Data that is too long for the crate is skipped.
/// - Configs that aren't in [bech32_configs] are skipped.
fn check_bech32_decode_for(config: &Bech32<'static>, data: &[u8]) {
    if data.len() <= BECH32_CODE_LENGTH && bech32_configs().contains(config) {
        check_same(config, data, bech32_decode(*config, data), Accepts::Valid);
    }
}

/// Checks that the data decodes as the 5-bit values of the config the same as with `bech32`.
///
/// # Note
/// - Data that is too long for the crate is skipped.
/// - Configs that aren't in [bech32_values_configs] are skipped.
fn check_bech32_values_decode_for(config: &Bech32Values<'static>, data: &[u8]) {
    if data.len() <= BECH32_CODE_LENGTH && bech32_values_configs().contains(config) {
        check_same(
            config,
            data,
            bech32_values_decode(*config, data),
            Accepts::Valid,
        );
    }
}

/// Checks that the data decodes as bech32 5-bit values the same as with the `bech32` crate.
///
/// # Note
/// - Data that is too long for the crate is skipped.
fn check_bech32_values_decode(data: &[u8]) {
    if data.len() <= BECH32_CODE_LENGTH {
        for config in bech32_values_configs() {
            check_same(
                &config,
                data,
                bech32_values_decode(config, data),
                Accepts::Valid,
            );
        }
    }
}

/// Decodes 5-bit values with the `bech32` crate without byte padding validation.
///
/// # Note
/// - It's `None` if the data is invalid or has another human-readable part.
fn bech32_values_decode(config: Bech32Values, data: &[u8]) -> Option<Vec<u8>> {
    let text: &str = str::from_utf8(data).ok()?;
    let checked: CheckedHrpstring = match config.variant() {
        Variant::Bech32 => CheckedHrpstring::new::<bech32::Bech32>(text),
        Variant::Bech32m => CheckedHrpstring::new::<bech32::Bech32m>(text),
    }
    .ok()?;
    (checked.hrp().to_lowercase() == config.hrp()).then(|| {
        checked
            .fe32_iter::<core::iter::Empty<u8>>()
            .map(Fe32::to_u8)
            .collect()
    })
}

/// Checks that the data decodes as a segwit address the same as with the `bech32` crate.
fn check_segwit_decode(data: &[u8]) {
    let reference: Option<Vec<u8>> = str::from_utf8(data)
        .ok()
        .and_then(|text: &str| bech32::segwit::decode(text).ok())
        .filter(|(hrp, _, _): &(Hrp, Fe32, Vec<u8>)| hrp.to_lowercase() == "bc")
        .map(|(_, version, program): (Hrp, Fe32, Vec<u8>)| {
            [&[version.to_u8()], program.as_slice()].concat()
        });
    check_same(&Segwit::BITCOIN, data, reference, Accepts::Valid);
}

/// Checks that the data decodes in bech32 the same as with the `bech32` crate.
///
/// # Note
/// - Data that is too long for the crate is skipped.
fn check_bech32_decode(data: &[u8]) {
    if data.len() <= BECH32_CODE_LENGTH {
        for config in bech32_configs() {
            check_same(&config, data, bech32_decode(config, data), Accepts::Valid);
        }
    }
}

/// Decodes the data with the `bech32` crate.
///
/// # Note
/// - It's `None` if the data is invalid or has another human-readable part.
/// - The human-readable part and the padding are checked like [Bech32::is_valid].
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

/// Checks that the data decodes in the block formats the same as with the reference crates.
///
/// # Note
/// - The block formats are hex, base-32, base-45, base-64 and base-85.
fn check_block_decode(data: &[u8]) {
    check_same(&Hex::LOWER, data, hex::decode(data).ok(), Accepts::Valid);
    for (base_32, reference, accepts) in base_32_pairs() {
        check_same(base_32, data, reference.decode(data).ok(), *accepts);
    }
    check_base_45_decode(data);
    for (base_64, engine) in base_64_pairs() {
        check_same(&base_64, data, engine.decode(data).ok(), Accepts::Canonical);
    }
    check_z85_decode(data);
}

/// Checks that the data decodes in the radix formats the same as with the reference crates.
///
/// # Note
/// - The radix formats are base-36, base-58 and base-62.
fn check_radix_decode(data: &[u8]) {
    check_base_36_decode(data);
    let text: Option<&str> = str::from_utf8(data).ok();
    for (base_58, alphabet) in base_58_pairs() {
        let reference: Option<Vec<u8>> = bs58::decode(data).with_alphabet(alphabet).into_vec().ok();
        check_same(&base_58, data, reference, Accepts::Valid);
    }
    for (base_62, chars) in base_62_pairs() {
        let reference: Option<Vec<u8>> =
            text.and_then(|text: &str| base_x::decode(chars, text).ok());
        check_same(&base_62, data, reference, Accepts::Valid);
    }
}

/// Checks that the coder accepts the data like a reference crate does.
///
/// # Note
/// - The accepted data must decode the same.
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

/// Checks that the data percent decodes the same as with `percent-encoding`.
///
/// # Note
/// - `percent-encoding` decodes any data.
fn check_percent_decode(data: &[u8]) {
    check_unreserved_decode(data);
    check_form_decode(data);
}

/// Checks that the data decodes with `Percent::UNRESERVED` the same as with `percent-encoding`.
fn check_unreserved_decode(data: &[u8]) {
    let expected: Vec<u8> = percent_decode(data).collect();
    assert_eq!(Percent::UNRESERVED.decode_as_vec(data).ok(), Some(expected));
}

/// Checks that the data decodes with `Percent::FORM` the same as with `percent-encoding`.
///
/// # Note
/// - A `+` is decoded as a space.
fn check_form_decode(data: &[u8]) {
    let plus_as_space: Vec<u8> = data
        .iter()
        .map(|b: &u8| if *b == b'+' { b' ' } else { *b })
        .collect();
    let expected: Vec<u8> = percent_decode(&plus_as_space).collect();
    assert_eq!(Percent::FORM.decode_as_vec(data).ok(), Some(expected));
}
