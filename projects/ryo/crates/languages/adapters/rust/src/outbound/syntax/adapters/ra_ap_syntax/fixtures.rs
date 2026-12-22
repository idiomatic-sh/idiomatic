//! What the conformance holds the adapter to, which only tests and the `fixtures` feature use: the library's own walk of a tree and
//! its own reading of the items of a file.

use crate::domain::syntax::types::LiteralDecoder;
pub(crate) mod oracle;
pub(crate) mod walk;

/// The same conversion as the live adapter for hand-written syntax fixtures.
pub(crate) fn decoder() -> LiteralDecoder {
    super::schemas::string_value
}
