# Fuzz Tests

The fuzz tests of `enc` check configs of every format with
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz).

The targets check the properties of the traits.
They also compare the formats with the common crates for them.

- `encode` encodes any data.
  The result must be canonical, decode back to the data and match the reference crates.
- `decode` decodes and validates any data.
  It must never panic. It must only fail on invalid data and match the reference crates.
- `decode_edited` does the same as `decode` with encoded data that has a few edits.
  Most of that data is almost valid.
- `parts` codes any data in parts of any sizes with configs of every incremental format.
  The result must match coding it at once.

The reference crates are only dependencies of this crate.
So `enc` doesn't depend on them.

## Running

```sh
cargo install cargo-fuzz
cargo +nightly fuzz run decode_edited
```
