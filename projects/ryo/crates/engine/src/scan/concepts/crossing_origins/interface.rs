//! Static `ProjectTables` contract implemented by cross-file project population providers.

use super::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use ryo_language::{FileProject, NoteRequest, SourcePath};
use ryo_relations::{catalog::types::Relation, cells::types::FileId};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;

/// A file's share of cross-file project data, built once per selected layout.
pub trait ProjectTables<K>: Sync {
    /// Requests per-file project notes during the walk when an active layout part needs them.
    fn reads_in_visit(&self) -> NoteRequest;

    /// Writes precollected witness rows for screening checks; `Unavailable` discards tentative rows.
    fn witness<W>(
        &self,
        part: Relation,
        path: SourcePath<'_>,
        file: FileId,
        words: &mut Dictionary,
        output: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill;

    /// Populates each live selected layout relation once per file using path, observer, and notes.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] or a table refusal when the layout read fails.
    fn file_tables<O, W>(
        &self,
        request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill;
}
