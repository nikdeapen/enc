# Future

This document lists the planned work that is not started yet.

## Project

- Add fuzz tests for encoding & decoding.
- Profile & optimize encoding & decoding for latency, throughput & memory usage.
- Audit the `unsafe` blocks for soundness & minimize their use.
- Add doc examples to the public traits & types for docs.rs.
- Add `serde` support for the encoded types.

## Data

- Add base-32 & other common encoding formats.
- Add optional backends like `faster-hex` for speed.
- Add `&str` methods to skip the `.as_bytes()` boilerplate.
- Add incremental encoding & decoding for data that doesn't fit in memory.
- Make more constructors `const`.

## Value

- Add async variants of `EncodeToWrite` & `DecodeFromRead`.

## Errors

- Add context to the errors, like the byte offset where decoding failed.
