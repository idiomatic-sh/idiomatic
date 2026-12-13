//! Grammar selected by the Rust provider.
use super::types::Kind;

/// Numeric grammar shared by parser and readers.
pub(crate) trait Syntax {
    /// Return the numeric code used in the element table.
    fn bits(&self, kind: Kind) -> ryo_language::KindBits;
    /// Recover a grammar kind from the element table.
    fn kind(&self, bits: ryo_language::KindBits) -> Kind;
    /// Collect names in grammar order.
    fn names(&self) -> ryo_language::WalkKinds;
}
