# enc

[![Crates.io](https://img.shields.io/crates/v/enc.svg)](https://crates.io/crates/enc)
[![Docs.rs](https://docs.rs/enc/badge.svg)](https://docs.rs/enc)
[![License: MIT](https://img.shields.io/crates/l/enc.svg)](https://opensource.org/licenses/MIT)

This library encodes and decodes binary data as text.

- **One interface.** Hex, base-64, percent, bech32 and the other formats have the same functions.
- **Fast.** Most formats use SIMD on x86 and 64-bit ARM.
- **Clear errors.** Validation says what is wrong with the data and where.
- **Portable.** It has no required dependencies. It also works without `std` or an allocator.

```toml
enc = "0.24.0"
```

## Example

```rust
use enc::base_64::Base64;

fn main() -> Result<(), enc::Error> {
    let encoded: String = Base64::STANDARD.encode_as_string(b"Hello, World!");
    assert_eq!(encoded, "SGVsbG8sIFdvcmxkIQ==");

    let decoded: Vec<u8> = Base64::STANDARD.decode_as_vec(&encoded)?;
    assert_eq!(decoded, b"Hello, World!");

    Ok(())
}
```

Decoding doesn't validate the data. See [Validation](#validation) for data you don't trust.

## Formats

Each format has a type with constants for its common configs.

| Feature   | Type                     | Configs                                     |
|-----------|--------------------------|---------------------------------------------|
| `base-32` | [`base_32::Base32`]      | `STANDARD`, `HEX`, `CROCKFORD`, `Z_BASE_32` |
| `base-36` | [`base_36::Base36`]      | `LOWER`, `UPPER`                            |
| `base-45` | [`base_45::Base45`]      | The type itself                             |
| `base-58` | [`base_58::Base58`]      | `BITCOIN`, `RIPPLE`, `FLICKR`               |
| `base-62` | [`base_62::Base62`]      | `STANDARD`, `INVERTED`                      |
| `base-64` | [`base_64::Base64`]      | `STANDARD`, `URL_SAFE`                      |
| `base-85` | [`base_85::Base85`]      | `Z85`, `ASCII85`, `GIT`                     |
| `bech32`  | [`bech32::Bech32`]       | Created with `new`                          |
| `bech32`  | [`bech32::Bech32Values`] | Created with `new`                          |
| `bech32`  | [`bech32::Segwit`]       | `BITCOIN`, `TESTNET`, `REGTEST`             |
| `hex`     | [`hex::Hex`]             | `LOWER`, `UPPER`                            |
| `percent` | [`percent::Percent`]     | `UNRESERVED`, `FORM`                        |

- Base-36, base-58 and base-62 are for short data.
  The time to code the data grows with the square of its length.
  So limit the length of data you don't trust.
- Z85 pads a short last block with zeros. Keep the length of unaligned data to recover it.
- `Bech32Values` codes 5-bit values instead of bytes.
  This fits data like the tagged fields of Lightning invoices.

### Custom Configs

Every config can be a constant.

```rust
use enc::Case;
use enc::base_64::Base64;
use enc::bech32::{Bech32, Variant};
use enc::percent::{Percent, SpecialSet};

const UNPADDED: Base64 = Base64::STANDARD.without_padding();
assert_eq!(UNPADDED.encode_as_string("Hello"), "SGVsbG8");

const PATH: Percent = Percent::new(SpecialSet::from_chars(b"-._~/"), Case::Upper);
assert_eq!(PATH.encode_as_string("/a b"), "/a%20b");

const NPUB: Bech32 =
    Bech32::new("npub", Variant::Bech32, Case::Lower).expect("the config is valid");
assert_eq!(NPUB.encode_as_string("Hi"), "npub1fp5syytl73");
```

## Validation

Decoding skips validation to be fast. Invalid data never causes a panic.
But it can decode to wrong bytes without an error.
The `validated` decoder checks the data first.

```rust
use enc::hex::Hex;

let error: enc::Error = Hex::LOWER
    .validated()
    .decode_as_vec("48z9")
    .expect_err("the data is invalid");
assert_eq!(error.index(), Some(2));
assert_eq!(error.message(), Some("invalid char"));
let message: &str = "invalid encoded data at index 2: invalid char 'z'";
assert_eq!(error.to_string(), message);

// Either case is valid. Only the case of the config is canonical.
assert!(Hex::LOWER.is_valid("4A"));
assert!(!Hex::LOWER.is_canonical("4A"));
assert!(Hex::LOWER.is_canonical("4a"));
```

- `is_valid` accepts any valid form of the data. (ex: base-64 without its padding)
- `is_canonical` only accepts the form that encoding produces.
  Use it for data that is compared or hashed.
- `validate` and `validate_canonical` return an error that says what is wrong.

## Strings, Vecs and Slices

| Target                     | Encoding                            | Decoding          |
|----------------------------|-------------------------------------|-------------------|
| A new string or vec        | `encode_as_string`, `encode_as_vec` | `decode_as_vec`   |
| The end of a string or vec | `encode_to_string`, `encode_to_vec` | `decode_to_vec`   |
| A slice                    | `encode_to_slice`                   | `decode_to_slice` |

A slice needs no allocator. An array can get its length from `encoded_len_for` at compile time.

```rust
use enc::hex::Hex;

const LEN: usize = Hex::LOWER.encoded_len_for(4);

let mut target: [u8; LEN] = [0; LEN];
let len: usize = Hex::LOWER
    .encode_to_slice([0xDE, 0xAD, 0xBE, 0xEF], &mut target)
    .expect("the target has room");
assert_eq!(&target[..len], b"deadbeef");
```

The traits [`Encoder`], [`StringEncoder`], [`Decoder`] and [`Validator`] have the same functions.
Use them for code that takes any format.

## Streaming

[`EncodeWriter`] and [`DecodeReader`] code data in parts. The data doesn't have to fit in memory.

```rust
use enc::base_64::Base64;
use enc::{DecodeReader, EncodeWriter};
use std::io::{Read, Write};

fn main() -> std::io::Result<()> {
    let mut writer: EncodeWriter<Base64, Vec<u8>> =
        EncodeWriter::new(Base64::STANDARD, Vec::default());
    writer.write_all(b"Hello, ")?;
    writer.write_all(b"World!")?;
    let encoded: Vec<u8> = writer.finish()?;
    assert_eq!(encoded, b"SGVsbG8sIFdvcmxkIQ==");

    let mut reader: DecodeReader<Base64, &[u8]> =
        DecodeReader::new(Base64::STANDARD, encoded.as_slice());
    let mut decoded: String = String::default();
    reader.read_to_string(&mut decoded)?;
    assert_eq!(decoded, "Hello, World!");

    Ok(())
}
```

- Hex, base-32, base-45, base-64, base-85 and percent can stream.
- Call `finish` at the end. It writes the last bytes.
- The reader doesn't validate the data.

## Serde

With the `serde` feature, a field can be an encoded string.

```rust
# #[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
struct Key {
    #[serde(with = "enc::hex::serde")]
    id: [u8; 32],
}
```

- Every format but base-85 and bech32 has a `serde` module for its default config.
- The functions of [`enc::serde`] take any config.
- Deserializing validates the string.
- A human-readable format, like JSON, gets the encoded string. Any other format gets the bytes.

## Features

All encoding formats and `std` are included by default.
Turn the defaults off to only build what you use.

```sh
cargo add enc --no-default-features --features std,hex
```

- `full`: all the encoding formats. Each one also has its own feature.
- `std`: streaming. It includes `alloc`. The crate is `no_std` without it.
- `alloc`: strings, vecs and more detailed errors.
- `serde`: the serde integration. It adds a dependency.
- `dev`: utilities for testing encoding implementations. They are not covered by semver.

## Issues and Contributing

See the [GitHub issues](https://github.com/nikdeapen/enc/issues) for known issues and planned work.
See [CONTRIBUTING.md](https://github.com/nikdeapen/enc/blob/master/CONTRIBUTING.md) for guidelines.

[`base_32::Base32`]: https://docs.rs/enc/latest/enc/base_32/struct.Base32.html
[`base_36::Base36`]: https://docs.rs/enc/latest/enc/base_36/struct.Base36.html
[`base_45::Base45`]: https://docs.rs/enc/latest/enc/base_45/struct.Base45.html
[`base_58::Base58`]: https://docs.rs/enc/latest/enc/base_58/struct.Base58.html
[`base_62::Base62`]: https://docs.rs/enc/latest/enc/base_62/struct.Base62.html
[`base_64::Base64`]: https://docs.rs/enc/latest/enc/base_64/struct.Base64.html
[`base_85::Base85`]: https://docs.rs/enc/latest/enc/base_85/struct.Base85.html
[`bech32::Bech32`]: https://docs.rs/enc/latest/enc/bech32/struct.Bech32.html
[`bech32::Bech32Values`]: https://docs.rs/enc/latest/enc/bech32/struct.Bech32Values.html
[`bech32::Segwit`]: https://docs.rs/enc/latest/enc/bech32/struct.Segwit.html
[`hex::Hex`]: https://docs.rs/enc/latest/enc/hex/struct.Hex.html
[`percent::Percent`]: https://docs.rs/enc/latest/enc/percent/struct.Percent.html
[`Encoder`]: https://docs.rs/enc/latest/enc/trait.Encoder.html
[`StringEncoder`]: https://docs.rs/enc/latest/enc/trait.StringEncoder.html
[`Decoder`]: https://docs.rs/enc/latest/enc/trait.Decoder.html
[`Validator`]: https://docs.rs/enc/latest/enc/trait.Validator.html
[`EncodeWriter`]: https://docs.rs/enc/latest/enc/struct.EncodeWriter.html
[`DecodeReader`]: https://docs.rs/enc/latest/enc/struct.DecodeReader.html
[`enc::serde`]: https://docs.rs/enc/latest/enc/serde/index.html
