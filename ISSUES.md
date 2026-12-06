# Issues

This document lists the issues with code that already exists.

## Var-Int

- Add slice decoding without `std`, since the `DecodeFromSlice` impls read through `std::io::Read`.
