use crate::base_64::Base64Encoder;
use crate::base_64::table::Table;
#[cfg(feature = "alloc")]
use alloc::sync::Arc;

/// A base-64 encoding table.
pub type EncodingTable = Table<64>;

impl Table<64> {
    //! Special Tables

    /// The standard encoding table.
    pub(in crate::data::base_64) const STANDARD: Self = Self::Static(
        &Self::create_custom_encoding_table(Base64Encoder::DEFAULT_V63, Base64Encoder::DEFAULT_V64),
    );

    /// The URL-safe encoding table.
    pub(in crate::data::base_64) const URL_SAFE: Self =
        Self::Static(&Self::create_custom_encoding_table(
            Base64Encoder::URL_SAFE_V63,
            Base64Encoder::URL_SAFE_V64,
        ));
}

impl Table<64> {
    //! Construction

    /// Gets the encoding table for the 63rd & 64th values. Returns the static table if available.
    ///
    /// Returns `None` for a custom table without the `alloc` feature.
    pub fn get_encoding_table(v63: u8, v64: u8) -> Option<Self> {
        match (v63, v64) {
            (Base64Encoder::DEFAULT_V63, Base64Encoder::DEFAULT_V64) => Some(Self::STANDARD),
            (Base64Encoder::URL_SAFE_V63, Base64Encoder::URL_SAFE_V64) => Some(Self::URL_SAFE),
            #[cfg(feature = "alloc")]
            (v63, v64) => Some(Self::Reference(Arc::new(
                Self::create_custom_encoding_table(v63, v64),
            ))),
            #[cfg(not(feature = "alloc"))]
            _ => None,
        }
    }

    /// Creates a custom encoding table.
    pub(in crate::data::base_64) const fn create_custom_encoding_table(
        v63: u8,
        v64: u8,
    ) -> [u8; 64] {
        let mut t: [u8; 64] = [0xFF; 64];

        let mut i: usize = 0;
        while i < 26 {
            t[i] = b'A' + i as u8;
            i += 1;
        }
        while i < 52 {
            t[i] = b'a' + (i - 26) as u8;
            i += 1;
        }
        while i < 62 {
            t[i] = b'0' + (i - 52) as u8;
            i += 1;
        }
        t[62] = v63;
        t[63] = v64;

        t
    }
}

impl Table<64> {
    //! Properties

    /// Gets the 63rd & 64th values. `(v63, v64)`
    pub fn values(&self) -> (u8, u8) {
        let table: &[u8; 64] = self.table();
        (table[62], table[63])
    }
}

impl Default for Table<64> {
    fn default() -> Self {
        Self::STANDARD
    }
}

#[cfg(test)]
mod tests {
    use crate::base_64::Base64Encoder;
    use crate::base_64::encode::encoding_table::EncodingTable;

    #[test]
    fn fn_get_encoding_table() {
        let standard: Option<EncodingTable> = EncodingTable::get_encoding_table(
            Base64Encoder::DEFAULT_V63,
            Base64Encoder::DEFAULT_V64,
        );
        assert!(matches!(standard, Some(EncodingTable::Static(_))));

        let url_safe: Option<EncodingTable> = EncodingTable::get_encoding_table(
            Base64Encoder::URL_SAFE_V63,
            Base64Encoder::URL_SAFE_V64,
        );
        assert!(matches!(url_safe, Some(EncodingTable::Static(_))));

        let custom: Option<EncodingTable> = EncodingTable::get_encoding_table(b'!', b'@');
        #[cfg(feature = "alloc")]
        assert!(matches!(custom, Some(EncodingTable::Reference(_))));
        #[cfg(not(feature = "alloc"))]
        assert!(custom.is_none());
    }

    #[test]
    fn fn_encoding_table() {
        let table: EncodingTable = EncodingTable::default();
        let t: &[u8; 64] = table.table();
        assert_eq!(t[0], b'A');
        assert_eq!(t[25], b'Z');
        assert_eq!(t[26], b'a');
        assert_eq!(t[51], b'z');
        assert_eq!(t[52], b'0');
        assert_eq!(t[61], b'9');
        assert_eq!(t[62], Base64Encoder::DEFAULT_V63);
        assert_eq!(t[63], Base64Encoder::DEFAULT_V64);
    }
}
