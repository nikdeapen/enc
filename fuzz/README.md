# Fuzz Tests

The fuzz tests of `enc`, which check every config of every format with [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz).

The targets check the properties of the traits & compare the formats with the common crates for them:

- `encode` encodes any data, which must be canonical, decode back to the data & match the reference crates.
- `decode` decodes & validates any data, which must not panic, fail only when invalid & match the reference crates.
- `decode_edited` does the same as `decode` with encoded data that has a few edits, so most of it is almost valid.
- `parts` encodes & decodes any data in parts of any sizes with each incremental config, which must match coding it at once.
- `var_int` decodes any data as each var-int type & round trips a value from it, which must match a reference decoder written from the spec.

The reference crates are only dependencies of this crate, so `enc` doesn't depend on them.

## Running

```sh
cargo install cargo-fuzz
cargo +nightly fuzz run decode_edited
```
