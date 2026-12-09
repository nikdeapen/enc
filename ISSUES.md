# Issues

This document lists the issues with code that already exists.

## Data

- Share the logic that the NEON & SSSE3 kernels of base-32, base-64 & percent copy around their intrinsics.

## Var-Int

- Add slice decoding without `std`, since the `DecodeFromSlice` impls read through `std::io::Read`.
