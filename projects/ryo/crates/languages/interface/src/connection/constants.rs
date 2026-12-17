//! Unsupported syntax rendering and package version macro for `connection`.

/// Canonical `RenderReason` code returned by the wrapper when a language does not support syntax rendering.
pub(crate) const UNRENDERED_LANGUAGE_REASON: u8 = 24;

/// Expands to the calling language crate's `CARGO_PKG_VERSION`.
#[doc(hidden)]
#[macro_export]
macro_rules! language_crate_version {
    () => {
        ::core::env!("CARGO_PKG_VERSION")
    };
}
