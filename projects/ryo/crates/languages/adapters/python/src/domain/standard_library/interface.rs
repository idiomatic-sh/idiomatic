//! The `standard_library` concept's interface.

use super::types::{ModulePath, StandardLibraryMembership, TargetVersion};
use crate::domain::model::types::TextBuffer;
use crate::domain::node::types::SyntaxFile;

/// The `standard_library` concept interface.
pub(crate) trait StandardLibrary {
    /// Batch writer bound to the requesting worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteStandardLibrary;

    /// Borrow the kit once for a complete file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Whether the first component of an absolute module path is in the selected
    /// Python release's standard library. Platform-specific modules remain members
    /// on every host, matching the language catalog rather than local availability.
    #[must_use = "returns a value that should be used by the caller"]
    fn contains(
        &self,
        target: TargetVersion,
        absolute_module: ModulePath<'_>,
    ) -> StandardLibraryMembership;
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteStandardLibrary {
    /// Emit the complete result of one file request.
    fn standard_library_import_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        target: TargetVersion,
        names: &mut TextBuffer,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StandardLibraryImportRow>,
    );
}
