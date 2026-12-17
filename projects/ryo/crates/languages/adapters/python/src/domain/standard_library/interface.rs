//! The `standard_library` concept's interface.
use super::types::{ModulePath, StandardLibraryMembership, TargetVersion};
use crate::domain::model::types::TextBuffer;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::RowsServicePort as Rows;
use ryo_language::StandardLibraryImportRow;

/// The `standard_library` concept interface.
pub(crate) trait StandardLibraryServicePort: WriteStandardLibraryServicePort {
    /// The observer shared by projections of this worker.
    type Recorder: Instruments;
    /// Borrow the selected observer.
    fn instruments(&self) -> &Self::Recorder;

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
pub(crate) trait WriteStandardLibraryServicePort {
    /// One bound destination for this import pass.
    type Output<'a, O: Rows<StandardLibraryImportRow> + 'a>: From<(&'a Self, &'a mut O)>
        + StandardImportServicePort
    where
        Self: 'a;
}
/// One requested projection and its bound row destination.
pub(crate) trait StandardImportServicePort {
    /// Emit the complete result of one file request.
    fn standard_library_import_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        target: TargetVersion,
        names: &mut TextBuffer,
        words: &mut Dictionary,
    );
}
