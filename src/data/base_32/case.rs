/// The case of the letters of encoded data.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub enum Case {
    /// Uppercase letters, like `ABC`.
    Upper,

    /// Lowercase letters, like `abc`.
    Lower,
}
