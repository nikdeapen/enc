# Contributing

Contributions are welcome! Feel free to open an issue or submit a pull request on
[GitHub](https://github.com/nikdeapen/enc).

## Guidelines

- **No required dependencies.** The only dependency is optional, behind its `serde` feature.
  Do not add other crates. The fuzz tests are a separate crate, so the crates they compare with are not dependencies of `enc`.
- **Feature gating.** New formats should be behind a feature flag.
- **Unsafe code.** Use `unsafe` where it makes the code faster, as long as the public API stays sound. Document the safety invariants.
- **Testing.** Run all tests before submitting with `cargo test --all-features`.
- **Fuzzing.** Fuzz a change to a format from the `fuzz` folder with `cargo +nightly fuzz run decode_edited`.

## Commits

A commit message is a tag with one sentence in the past tense. Example:

```text
[hex] Added the AVX2 encoder.
```

There shouldn't be a description.

### Tags

The tag denotes the section of the code base the commit is relevant to.

The project:

- `[cargo]`: the project, typically anything outside the `src` folder.
- `[fuzz]`: the fuzz tests.
- `[core]`: the core traits, error type, and shared utilities in `src/util`.
- `[*]`: multiple sections of the code base.

The features:

- `[base-32]`: the base-32 encoding.
- `[base-36]`: the base-36 encoding.
- `[base-45]`: the base-45 encoding.
- `[base-58]`: the base-58 encoding.
- `[base-62]`: the base-62 encoding.
- `[base-64]`: the base-64 encoding.
- `[base-85]`: the base-85 encoding.
- `[bech32]`: the bech32 and bech32m encoding.
- `[hex]`: the hexadecimal encoding.
- `[percent]`: the URL percent encoding.
- `[serde]`: the serde integration.
- `[dev]`: the testing utilities.
