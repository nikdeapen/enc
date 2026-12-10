# Future

This document lists the planned work that is not started yet.

## Project

- Profile & optimize encoding & decoding for latency, throughput & memory usage.
- Audit the `unsafe` blocks for soundness & minimize their use.
- Add doc examples to the public traits & types for docs.rs.
- Add `serde` support for the encoded types.

## Data

- Add AVX2 kernels for hex, base-32, base-64 & percent on x86.
- Add NEON & SSSE3 kernels for base-45 & base-85.

## Value

- Add async variants of `EncodeToWrite` & `DecodeFromRead`.
