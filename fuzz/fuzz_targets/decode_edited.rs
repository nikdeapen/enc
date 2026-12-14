#![no_main]

use enc_fuzz::{Edit, check_decode, check_reference_decode_for, coder_input, coders};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (Vec<u8>, Vec<Edit>)| {
    let (data, edits): (Vec<u8>, Vec<Edit>) = input;
    for coder in coders() {
        let input: Vec<u8> = coder_input(&**coder, &data);
        let mut encoded: Vec<u8> = coder.encode_as_vec(&input);
        for edit in &edits {
            edit.apply(&mut encoded);
        }
        check_decode(&**coder, &encoded);
        check_reference_decode_for(&**coder, &encoded);
    }
});
