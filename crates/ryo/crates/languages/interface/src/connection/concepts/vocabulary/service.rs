//! Literal constructors for static vocabulary and parser configuration identities.

use super::constants::EMPTY_STR;
use super::types::{
    ParseConfigurationIdentity, ParseConfigurationIdentityStorage, SkippedDirectory,
    SkippedDirectoryStorage, wrap_configuration_identity, wrap_skipped_directory,
};

/// Static byte array passed to `const fn literal` constructors.
type StaticBytes<const N: usize> = &'static [u8; N];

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
            Ok(text) => wrap_skipped_directory(SkippedDirectoryStorage(text)),
            Err(_) => wrap_skipped_directory(SkippedDirectoryStorage(EMPTY_STR)),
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
            Ok(text) => wrap_configuration_identity(ParseConfigurationIdentityStorage(text)),
            Err(_) => wrap_configuration_identity(ParseConfigurationIdentityStorage(EMPTY_STR)),
        }
    }
}
