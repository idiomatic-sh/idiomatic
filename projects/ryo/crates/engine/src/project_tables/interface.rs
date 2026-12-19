//! Static `ProjectTablesServicePort` contract implemented by cross-file project population providers.

use super::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::types::NoteRequest;
use ryo_relations::{catalog::types::Relation, cells::types::FileId};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;

/// A file's share of cross-file project data, built once per selected layout.
pub trait ProjectTablesServicePort<K>: Sync {
    /// Requests per-file project notes during the walk when an active layout part needs them.
    fn reads_in_visit(&self) -> NoteRequest;

    /// Bind a witness output column set.
    type Witness<'a, W>: From<(&'a Self, &'a mut W)> + WitnessServicePort
    where
        Self: 'a,
        W: TableFill + 'a;
    /// Bind the observer and outputs for a single file.
    type File<'a, O, W>: From<(&'a Self, (&'a O, &'a mut [W]))> + FileTablesServicePort
    where
        Self: 'a,
        O: FileProject + 'a,
        W: TableFill + 'a;
}
/// Build a screening witness for one selected relation.
pub trait WitnessServicePort {
    /// Writes precollected witness rows for screening checks; `Unavailable` discards tentative rows.
    fn witness(
        self,
        part: Relation,
        path: SourcePath<'_>,
        file: FileId,
        words: &mut Dictionary,
    ) -> WitnessAvailability;
}
/// Populate a complete file layout.
pub trait FileTablesServicePort {
    /// Populates each live selected layout relation once per file using path, observer, and notes.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] or a table refusal when the layout read fails.
    fn file_tables(self, request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal>;
}
