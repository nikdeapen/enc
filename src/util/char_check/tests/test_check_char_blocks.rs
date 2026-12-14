use crate::util::{add_char, check_char_blocks};

/// The chars of the set the tests check against.
const CHARS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Gets the low bits of the `CHARS`.
fn low_bits() -> [u8; 16] {
    let mut low_bits: [u8; 16] = [0; 16];
    for c in CHARS {
        add_char(&mut low_bits, *c);
    }
    low_bits
}

/// Creates `len` bytes of the `CHARS`.
fn data(len: usize) -> Vec<u8> {
    CHARS.iter().copied().cycle().take(len).collect()
}

/// Checks `check` on valid lengths from 0 to 200.
fn assert_full_blocks(check: fn(&[u8; 16], &[u8]) -> Option<usize>) {
    let test_cases: &[(usize, Option<usize>)] = &[
        (0, Some(0)),
        (63, Some(0)),
        (64, Some(64)),
        (127, Some(64)),
        (128, Some(128)),
        (200, Some(192)),
    ];
    for (len, expected) in test_cases {
        let result: Option<usize> = check(&low_bits(), &data(*len));
        assert_eq!(result, *expected, "len={len}");
    }
}

/// Checks `check` with valid and invalid chars placed at every index of a 130-byte buffer.
fn assert_char_at_each_index(check: fn(&[u8; 16], &[u8]) -> Option<usize>) {
    // The chars outside the set share a low nibble or a high nibble with chars in it.
    let test_cases: &[(u8, bool)] = &[
        (b'0', true),
        (b'z', true),
        (b'/', false),
        (b'@', false),
        (b'[', false),
        (b'{', false),
        (0x00, false),
        (0x7F, false),
        (0xB0, false),
        (0xC1, false),
        (0xFF, false),
    ];
    for (c, in_set) in test_cases {
        assert_char_at(check, *c, *in_set);
    }
}

/// Checks `check` with the `c` placed at every index of a 130-byte buffer.
///
/// # Note
/// - The 2 bytes past the full blocks aren't checked.
fn assert_char_at(check: fn(&[u8; 16], &[u8]) -> Option<usize>, c: u8, in_set: bool) {
    for at in 0..130 {
        let mut data: Vec<u8> = data(130);
        data[at] = c;
        let expected: Option<usize> = if in_set || at >= 128 { Some(128) } else { None };
        let result: Option<usize> = check(&low_bits(), &data);
        assert_eq!(result, expected, "c={c:#04X} at={at}");
    }
}

#[test]
fn full_blocks() {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if !crate::util::has_ssse3() {
        assert_eq!(check_char_blocks(&low_bits(), &data(128)), Some(0));
        return;
    }

    assert_full_blocks(check_char_blocks);

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    assert_full_blocks(crate::util::char_check::ssse3::check_char_blocks);
}

#[test]
fn char_at_each_index() {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if !crate::util::has_ssse3() {
        let mut data: Vec<u8> = data(130);
        data[0] = b'/';
        assert_eq!(check_char_blocks(&low_bits(), &data), Some(0));
        return;
    }

    assert_char_at_each_index(check_char_blocks);

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    assert_char_at_each_index(crate::util::char_check::ssse3::check_char_blocks);
}
