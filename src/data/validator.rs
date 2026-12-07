/// Responsible for validating encoded data.
pub trait Validator {
    /// Checks if the encoded `data` is valid.
    fn is_valid(&self, data: &[u8]) -> bool;

    /// Checks if the encoded `data` is canonical: valid & exactly what the encoding produces.
    ///
    /// Canonical data round-trips byte for byte, so it's the form to require when encoded data is compared or hashed.
    fn is_canonical(&self, data: &[u8]) -> bool;
}
