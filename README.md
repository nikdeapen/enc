# enc

[![Crates.io](https://img.shields.io/crates/v/enc.svg)](https://crates.io/crates/enc)
[![Docs.rs](https://docs.rs/enc/badge.svg)](https://docs.rs/enc)
[![License: MIT](https://img.shields.io/crates/l/enc.svg)](https://opensource.org/licenses/MIT)

This library aids in processing encoded data. No required dependencies: `serde` & `tokio` are optional.

```text
enc = "0.22.0"
```

## Features

All features except `dev` & the integrations are included by default.

### Platform

The crate is `no_std` without the `std` feature.

- `alloc` — Provides support for heap allocation, such as encoding to vecs & strings.
- `std` — Provides support for the standard library, such as encoding to writes & decoding from reads.

### Data Encoding

- `data` — Provides traits & utilities for encoding data.
- `base-32` — Provides support for base-32 encoded data.
- `base-36` — Provides support for base-36 encoded data.
- `base-45` — Provides support for base-45 encoded data.
- `base-58` — Provides support for base-58 encoded data.
- `base-62` — Provides support for base-62 encoded data.
- `base-64` — Provides support for base-64 encoded data.
- `base-85` — Provides support for base-85 encoded data.
- `bech32` — Provides support for bech32 & bech32m encoded data.
- `hex` — Provides support for hexadecimal encoded data.
- `percent` — Provides support for URL percent encoded data.

### Value Encoding

- `value` — Provides traits & utilities for encoding values.
- `var-int` — Provides support for variable-length encoded integers.

### Bundles

- `full-data` — Includes all the data encoding features.
- `full-value` — Includes all the value encoding features.
- `full` — Includes all the data & value encoding features.

### Integrations

These add an optional dependency.

- `serde` — Provides serde support for the var-ints, & for data as encoded strings with `#[serde(with = "...")]`.
- `tokio` — Provides async variants of the value write & read traits, with the I/O traits of tokio.

### Dev

- `dev` — Provides utilities for testing encoding implementations. (not covered by semver)

## Data & Value Encoding

There are separate traits for handling encoded data and encoded values.

The `src/data` folder holds the traits: `Encoder`, `StringEncoder`, `Decoder` and `Validator`. These traits provide an
interface for encoders that operate on byte slices, such as `base-32`, `base-64` & `hex`. It also holds the `Validated`
decoder, which validates the data before decoding it, & the `Case` of the encoded letters. The formats of fixed blocks
are also `IncrementalEncoder` & `IncrementalDecoder`, which code data in parts through an `EncodeWriter` or a
`DecodeReader`.

The `src/value` folder holds the traits: `EncodedLen`, `EncodeToSlice`, `EncodeToWrite` etc. These traits provide an
interface for values that know how to encode and decode themselves such as `var-int`. With the `tokio` feature, the
async variants like `EncodeToAsyncWrite` & `DecodeFromAsyncRead` code values with the I/O traits of tokio.

## Examples

### Base-32
```rust
use enc::base_32::Base32;

let encoded: String = Base32::STANDARD.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "JBSWY3DPFQQFO33SNRSCC===");

let decoded: Vec<u8> = Base32::STANDARD.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");

let decoded: Vec<u8> = Base32::CROCKFORD.decode_as_vec("91jp-rv3f-5gg5-evvj-dhj2-2")?;
assert_eq!(decoded, b"Hello, World!");
# Ok::<(), enc::Error>(())
```

Crockford's alphabet is for IDs that people read: decoding skips hyphens & reads `I` & `L` as `1` & `O` as `0`.

### Base-36
```rust
use enc::base_36::Base36;

let encoded: String = Base36::LOWER.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "fg3h7vqw7een6jwwnzmp");

let decoded: Vec<u8> = Base36::LOWER.decode_as_vec("FG3H7VQW7EEN6JWWNZMP")?;
assert_eq!(decoded, b"Hello, World!");
# Ok::<(), enc::Error>(())
```

### Base-45
```rust
use enc::base_45::Base45;

let encoded: String = Base45.encode_as_string(b"Hello!!");
assert_eq!(encoded, "%69 VD92EX0");

let decoded: Vec<u8> = Base45.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello!!");
# Ok::<(), enc::Error>(())
```

### Base-58
```rust
use enc::base_58::Base58;

let encoded: String = Base58::BITCOIN.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "72k1xXWG59fYdzSNoA");

let decoded: Vec<u8> = Base58::BITCOIN.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");
# Ok::<(), enc::Error>(())
```

### Base-62
```rust
use enc::base_62::Base62;

let encoded: String = Base62::STANDARD.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "1wJfrzvdbtXUOlUjUf");

let decoded: Vec<u8> = Base62::STANDARD.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");
# Ok::<(), enc::Error>(())
```

### Base-64
```rust
use enc::base_64::Base64;

let encoded: String = Base64::URL_SAFE.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "SGVsbG8sIFdvcmxkIQ");

let decoded: Vec<u8> = Base64::URL_SAFE.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");
# Ok::<(), enc::Error>(())
```

### Base-85
```rust
use enc::base_85::Base85;

let encoded: String = Base85::Z85.encode_as_string(b"\x86\x4f\xd2\x6f\xb5\x59\xf7\x5b");
assert_eq!(encoded, "HelloWorld");

let decoded: Vec<u8> = Base85::Z85.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"\x86\x4f\xd2\x6f\xb5\x59\xf7\x5b");
# Ok::<(), enc::Error>(())
```

Z85 pads a short last block with zeros, so keep the length of unaligned data to recover it.

### Bech32
```rust
use enc::Case;
use enc::bech32::{Bech32, Variant};

let npub: Bech32 = Bech32::new("npub", Variant::Bech32, Case::Lower).unwrap();

let encoded: String = npub.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "npub1fpjkcmr09ss9wmmjd3jzz59fdn9");

let decoded: Vec<u8> = npub.validated().decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");
# Ok::<(), enc::Error>(())
```

### Segwit
```rust
use enc::bech32::Segwit;

let address: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
let data: Vec<u8> = Segwit::BITCOIN.validated().decode_as_vec(address)?;
assert_eq!(data[0], 0); // the witness version
assert_eq!(Segwit::BITCOIN.encode_as_string(&data), address);
# Ok::<(), enc::Error>(())
```

`Bech32Values` codes the 5-bit values of bech32 data instead of bytes, like the tagged fields of Lightning invoices.

### Validation
```rust
use enc::base_64::Base64;

assert!(Base64::STANDARD.is_valid("SGVsbG8="));
assert!(Base64::STANDARD.is_canonical("SGVsbG8="));
assert!(!Base64::STANDARD.is_canonical("SGVsbG8"));

let error: enc::Error = Base64::STANDARD.validate("SGVsbG8=A").unwrap_err();
assert_eq!(error.index(), Some(7));
assert_eq!(error.to_string(), "invalid encoded data at index 7: the padding is not at the end");

let error: enc::Error = Base64::STANDARD.validate_canonical("SGVsbG8").unwrap_err();
assert_eq!(error.to_string(), "invalid encoded data: not canonical: the padding is missing");
```

Decoding does not validate the data, so check untrusted data with `is_valid` or `validate` first, or decode it with
`validated`.

### Hex
```rust
use enc::hex::Hex;

let encoded: String = Hex::LOWER.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "48656c6c6f2c20576f726c6421");

let decoded: Vec<u8> = Hex::LOWER.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");

let invalid: Result<Vec<u8>, enc::Error> = Hex::LOWER.validated().decode_as_vec("0z");
assert_eq!(invalid.unwrap_err().to_string(), "invalid encoded data at index 1: invalid char 'z'");
# Ok::<(), enc::Error>(())
```

### Percent Encoding
```rust
use enc::percent::Percent;

let encoded: String = Percent::UNRESERVED.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "Hello%2C%20World%21");

let decoded: Vec<u8> = Percent::UNRESERVED.decode_as_vec(&encoded)?;
assert_eq!(decoded, b"Hello, World!");

let encoded: String = Percent::FORM.encode_as_string(b"Hello, World!");
assert_eq!(encoded, "Hello%2C+World%21");
# Ok::<(), enc::Error>(())
```

### Variable-Length Integers
```rust
use enc::var_int::VarInt32;
use enc::{EncodeToSlice, DecodeFromReadPrefix};

let value: VarInt32 = VarInt32::from(123_456u32);
let bytes: Vec<u8> = value.encode_as_vec()?;

let decoded: VarInt32 = VarInt32::decode_from_read_prefix(&mut bytes.as_slice())?;
assert_eq!(decoded.value(), 123_456u32);
# Ok::<(), enc::Error>(())
```

### Streaming
```rust
use enc::base_64::Base64;
use enc::{DecodeReader, EncodeWriter};
use std::io::{Read, Write};

let mut writer: EncodeWriter<Base64, Vec<u8>> = EncodeWriter::new(Base64::STANDARD, Vec::default());
writer.write_all(b"Hello, ")?;
writer.write_all(b"World!")?;
let encoded: Vec<u8> = writer.finish()?;
assert_eq!(encoded, b"SGVsbG8sIFdvcmxkIQ==");

let mut reader: DecodeReader<Base64, &[u8]> = DecodeReader::new(Base64::STANDARD, encoded.as_slice());
let mut decoded: String = String::default();
reader.read_to_string(&mut decoded)?;
assert_eq!(decoded, "Hello, World!");
# Ok::<(), std::io::Error>(())
```

The formats of fixed blocks stream: hex, base-32, base-45, base-64, base-85 & percent.

### Serde
```rust
# #[cfg(feature = "serde")]
# mod example {
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Key {
    #[serde(with = "enc::hex::serde")]
    id: [u8; 32],
}
# }
```

With the `serde` feature, the formats with a common config have a `serde` module, & `enc::serde` codes with any config.
A human-readable format, like JSON, gets the encoded string, & any other format gets the bytes.

### Async
```rust
# #[cfg(feature = "tokio")]
# mod example {
use enc::var_int::VarInt32;
use enc::{DecodeFromAsyncRead, EncodeToAsyncWrite, Error};
use tokio::io::{AsyncRead, AsyncWrite};

async fn echo<R, W>(r: &mut R, w: &mut W) -> Result<usize, Error>
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let value: VarInt32 = VarInt32::decode_from_async_read(r).await?;
    value.encode_to_async_write(w).await
}
# }
```

## Issues & Contributing

See [ISSUES.md](https://github.com/nikdeapen/enc/blob/master/ISSUES.md) for known issues,
[FUTURE.md](https://github.com/nikdeapen/enc/blob/master/FUTURE.md) for planned work and
[CONTRIBUTING.md](https://github.com/nikdeapen/enc/blob/master/CONTRIBUTING.md) for guidelines.
