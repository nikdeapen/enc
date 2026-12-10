#![no_main]

use enc_fuzz::check_var_ints;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    check_var_ints(data);
});
