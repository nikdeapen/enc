#![no_main]

use enc_fuzz::check_incremental;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    check_incremental(data);
});
