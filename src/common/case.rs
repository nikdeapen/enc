/// The case of the letters of encoded data.
#[must_use]
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Case {
    /// Uppercase letters. (ex: `ABC`)
    Upper,

    /// Lowercase letters. (ex: `abc`)
    Lower,
}
