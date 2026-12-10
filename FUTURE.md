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
- Add incremental encoding & decoding for data that doesn't fit in memory.
- Add segwit addresses to bech32, which have a 5-bit witness version before the program.
- Add the 5-bit data of bech32, like the tagged fields of Lightning invoices.
- Add `validate_canonical`, with the reason that valid data isn't canonical.
- Add `#[must_use]` to the functions that only return a value, like the lengths & the checks.
- Implement the encoder traits for `Validated`, so a validated config can also encode.
- Make the length functions `const` where the format allows it.
- Show the chars of a `SpecialSet` in its `Debug`, instead of its bits.
- Add a `SpecialSet` constructor that rejects the chars the set can't hold, instead of dropping them.

## Value

- Add async variants of `EncodeToWrite` & `DecodeFromRead`.

## Errors

- Add context to the value errors, like the byte offset where decoding failed.
- Add a reason to the data errors without `alloc`, like a static message & an index.
