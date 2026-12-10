# Contributing

Contributions are welcome! Feel free to open an issue or submit a pull request on
[GitHub](https://github.com/nikdeapen/enc).

## Guidelines

- **No required dependencies.** The only dependencies are optional, behind their features: `serde` & `tokio`.
  Do not add other crates. The fuzz tests are a separate crate, so the crates they compare with are not dependencies of `enc`.
- **Feature gating.** New functionality should be behind a feature flag.
- **Unsafe code.** Use `unsafe` where it makes the code faster, as long as the public API stays sound. Document the safety invariants.
- **Testing.** Run all tests before submitting: `cargo test --features dev`
- **Fuzzing.** Fuzz a change to a format from the `fuzz` folder: `cargo +nightly fuzz run decode_edited`, or `var_int` for a change to the var-ints.

## Commits

A commit message is a tag with one sentence in the past tense. Example:

```text
[value] Added the slice decoder.
```

There shouldn't be a description.

### Tags

The tag denotes the section of the code base the commit is relevant to.

The project:

- `[cargo]`: the project, typically anything outside the `src` folder.
- `[fuzz]`: the fuzz tests.
- `[core]`: the error type & the shared utilities in `src/util`.
- `[*]`: multiple sections of the code base.

The features:

- `[data]`: the data encoding traits & utilities.
- `[base-32]`: the base-32 encoding.
- `[base-36]`: the base-36 encoding.
- `[base-45]`: the base-45 encoding.
- `[base-58]`: the base-58 encoding.
- `[base-62]`: the base-62 encoding.
- `[base-64]`: the base-64 encoding.
- `[base-85]`: the base-85 encoding.
- `[bech32]`: the bech32 & bech32m encoding.
- `[hex]`: the hexadecimal encoding.
- `[percent]`: the URL percent encoding.
- `[value]`: the value encoding traits & utilities.
- `[var-int]`: the variable-length encoded integers.
- `[dev]`: the testing utilities.
