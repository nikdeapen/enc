#![no_main]

use enc_fuzz::{check_encode, check_reference_encode, coders};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for coder in coders() {
        check_encode(&**coder, data);
    }
    check_reference_encode(data);
});
