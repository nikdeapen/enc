# Contributing

This guide outlines how contributions should be made to the codebase.

## Commits

Each commit is one coherent change. Its message is a tag with one sentence. Example:

```text
[cargo] Added the initial project.
```

### Tags

The tag denotes the section of the codebase the commit is relevant to.

- `[{format}]`: an encoding format, by the name of its feature. (ex: `[base-64]`)
- `[cargo]`: the project, typically anything outside the `src` folder.
- `[core]`: the core traits, the error type and the shared utilities in `src/util`.
- `[dev]`: the testing utilities.
- `[fuzz]`: the fuzz tests.
- `[serde]`: the serde integration.
- `[*]`: multiple sections of the codebase.

## Builds

Run the checks from the repository root.

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo doc --all-features --no-deps
```

Fuzz a change to a format too. The [fuzz tests](fuzz/README.md) have their own guide.
