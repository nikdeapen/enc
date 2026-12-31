use core::any::Any;
use core::fmt::Debug;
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
use enc::percent::{Percent, SpecialSet};
use enc::{Decoder, StringEncoder, Validator};
use std::sync::LazyLock;

/// The longest human-readable part of a [Bech32]. It has 83 chars.
const MAX_BECH32_HRP: &str =
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// The longest human-readable part of a [Segwit]. It has 78 chars.
const MAX_SEGWIT_HRP: &str =
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// The configs to check, with every format.
///
/// # Note
/// - They include custom configs for the options the constants don't cover.
static CODERS: LazyLock<Vec<Box<dyn Coder>>> = LazyLock::new(|| {
    vec![
        Box::new(Hex::LOWER),
        Box::new(Hex::UPPER),
        Box::new(Base32::STANDARD),
        Box::new(Base32::HEX),
        Box::new(Base32::CROCKFORD),
        Box::new(Base32::Z_BASE_32),
        Box::new(Base32::new(Alphabet::Crockford, Case::Lower, None).expect("the config is valid")),
        Box::new(Base32::new(Alphabet::Standard, Case::Lower, None).expect("the config is valid")),
        Box::new(
            Base32::new(Alphabet::Standard, Case::Upper, Some(b'.')).expect("the config is valid"),
        ),
        Box::new(Base32::new(Alphabet::Hex, Case::Lower, Some(b'=')).expect("the config is valid")),
        Box::new(
            Base32::new(Alphabet::Crockford, Case::Upper, Some(b'=')).expect("the config is valid"),
        ),
        Box::new(
            Base32::new(Alphabet::Crockford, Case::Upper, Some(b'.')).expect("the config is valid"),
        ),
        Box::new(
            Base32::new(Alphabet::ZBase32, Case::Upper, Some(b'=')).expect("the config is valid"),
        ),
        Box::new(Base36::LOWER),
        Box::new(Base36::UPPER),
        Box::new(Base45),
        Box::new(Base58::BITCOIN),
        Box::new(Base58::RIPPLE),
        Box::new(Base58::FLICKR),
        Box::new(Base62::STANDARD),
        Box::new(Base62::INVERTED),
        Box::new(Base64::STANDARD),
        Box::new(Base64::URL_SAFE),
        Box::new(Base64::new(b'+', b'/', None).expect("the config is valid")),
        Box::new(Base64::new(b'-', b'_', Some(b'.')).expect("the config is valid")),
        Box::new(Base64::new(b'!', b'@', Some(b'#')).expect("the config is valid")),
        Box::new(Base85::Z85),
        Box::new(Base85::ASCII85),
        Box::new(Base85::GIT),
        Box::new(Bech32::new("npub", Variant::Bech32, Case::Lower).expect("the config is valid")),
        Box::new(Bech32::new("bc", Variant::Bech32m, Case::Lower).expect("the config is valid")),
        Box::new(Bech32::new("a", Variant::Bech32, Case::Upper).expect("the config is valid")),
        Box::new(Bech32::new("BC", Variant::Bech32m, Case::Lower).expect("the config is valid")),
        Box::new(Bech32::new("1!~?", Variant::Bech32, Case::Lower).expect("the config is valid")),
        Box::new(
            Bech32::new(MAX_BECH32_HRP, Variant::Bech32m, Case::Lower)
                .expect("the config is valid"),
        ),
        Box::new(
            Bech32Values::new("lnbc", Variant::Bech32, Case::Lower).expect("the config is valid"),
        ),
        Box::new(
            Bech32Values::new("A", Variant::Bech32m, Case::Upper).expect("the config is valid"),
        ),
        Box::new(
            Bech32Values::new("1?", Variant::Bech32m, Case::Lower).expect("the config is valid"),
        ),
        Box::new(Segwit::BITCOIN),
        Box::new(Segwit::new("TB", Case::Upper).expect("the config is valid")),
        Box::new(Segwit::new(MAX_SEGWIT_HRP, Case::Lower).expect("the config is valid")),
        Box::new(Percent::UNRESERVED),
        Box::new(Percent::FORM),
        Box::new(Percent::new(SpecialSet::EMPTY, Case::Lower)),
        Box::new(Percent::new(SpecialSet::from_chars(b" +"), Case::Upper)),
        Box::new(Percent::new(SpecialSet::ALL, Case::Upper)),
        Box::new(Percent::new_form(
            SpecialSet::from_chars(b"!'()*"),
            Case::Lower,
        )),
    ]
});

/// A config that encodes, decodes and validates data.
///
/// # Note
/// - The fuzz targets check every config alike through it.
pub trait Coder: StringEncoder + Decoder + Validator + Debug + Any + Send + Sync {}

impl<C> Coder for C where C: StringEncoder + Decoder + Validator + Debug + Any + Send + Sync {}

/// Gets the configs to check, with every format.
///
/// # Note
/// - They include custom configs for the options the constants don't cover.
pub fn coders() -> &'static [Box<dyn Coder>] {
    &CODERS
}
