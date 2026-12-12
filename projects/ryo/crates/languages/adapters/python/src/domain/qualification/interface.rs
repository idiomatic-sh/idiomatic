//! The `qualification` concept's interface.

use super::types::{Builtin, Version};
use ryo_language::NameText;

/// The `qualification` concept interface.
pub(crate) trait Qualification {
    /// Batch writer bound to the requesting worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteQualification;

    /// Borrow the kit once for a complete file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Returns the first Python version providing builtin `name`, if it is a known builtin.
    #[must_use = "returns a value that should be used by the caller"]
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version>;
}

/// Stream the versioned builtins in catalog order.
pub(crate) trait WriteQualification {
    /// Emit the complete result of one file request.
    fn builtin_rows(&self, rows: &mut impl BuiltinRows);
}

/// Consume each name and its introduction version as the catalog is read.
pub(crate) trait BuiltinRows {
    /// Receive one known name.
    fn write(&mut self, builtin: Builtin);
}
