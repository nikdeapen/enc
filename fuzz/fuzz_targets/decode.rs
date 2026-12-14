#![no_main]

use enc_fuzz::{check_decode, check_reference_decode, coders};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for coder in coders() {
        check_decode(&**coder, data);
    }
    check_reference_decode(data);
});
