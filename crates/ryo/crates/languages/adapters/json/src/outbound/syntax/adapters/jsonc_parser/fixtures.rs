//! What the tests hold the `jsonc_parser` adapter to: standard tree projection, independent
//! library tree walk, and independent `serde_json` oracle.

pub(crate) mod oracle;
pub(super) mod projection;
pub(crate) mod walk;
