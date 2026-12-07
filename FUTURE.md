# Future

This document lists the planned work that is not started yet.

## Project

- Add fuzz tests for encoding & decoding.
- Profile & optimize encoding & decoding for latency, throughput & memory usage.
- Audit the `unsafe` blocks for soundness & minimize their use.
- Add doc examples to the public traits & types for docs.rs.
- Add `serde` support for the encoded types.

## Data

- Add other common encoding formats, like base-58 & base-85.
- Add AVX2 kernels for hex, base-32, base-64 & percent on x86.
- Add form encoding to percent, which encodes a space as a `+`.
- Add `&str` methods to skip the `.as_bytes()` boilerplate.
- Add incremental encoding & decoding for data that doesn't fit in memory.
- Make more constructors `const`.

## Value

- Add async variants of `EncodeToWrite` & `DecodeFromRead`.

## Errors

- Add context to the errors, like the byte offset where decoding failed.
