//! Literal constructors for static vocabulary and parser configuration identities.

use super::constants::{COLON_SEPARATOR, DOT_SEPARATOR, EMPTY_STR};
use super::types::{ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory};

/// Static byte array passed to `const fn literal` constructors.
type StaticBytes<const N: usize> = &'static [u8; N];

impl SegmentSeparator {
    /// Dot separator (`'.'`) for dot-delimited qualified spellings.
    pub const DOT: Self = Self(DOT_SEPARATOR);

    /// Colon separator (`':'`) for colon-delimited qualified spellings.
    pub const COLON: Self = Self(COLON_SEPARATOR);
}

impl SkippedDirectory {
    /// Constructs a `SkippedDirectory` from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not valid UTF-8.
    #[inline]
    #[must_use = "discarding the directory literal drops the skip entry"]
    pub const fn literal<const N: usize>(bytes: StaticBytes<N>) -> Self {
        let decoded = core::str::from_utf8(bytes);
        assert!(
            decoded.is_ok(),
            "SkippedDirectory::literal requires valid UTF-8 bytes",
        );
        match decoded {
            Ok(text) => Self(text),
            Err(_) => Self(EMPTY_STR),
        }
    }
}

impl ParseConfigurationIdentity<'static> {
    /// Constructs a static `ParseConfigurationIdentity` from UTF-8 bytes.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is not valid UTF-8.
    #[inline]
    #[must_use = "discarding the configuration identity drops the cache key"]
    pub const fn literal<const N: usize>(bytes: StaticBytes<N>) -> Self {
        let decoded = core::str::from_utf8(bytes);
        assert!(
            decoded.is_ok(),
            "ParseConfigurationIdentity::literal requires valid UTF-8 bytes",
        );
        match decoded {
            Ok(text) => Self(text),
            Err(_) => Self(EMPTY_STR),
        }
    }
}
