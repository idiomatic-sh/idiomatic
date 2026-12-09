//! Static `ProjectTables` contract implemented by cross-file project population providers.

use super::types::{ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileLanguage;
use ryo_language::{Bytes, FileProject, NoteRequest, SourcePath};
use ryo_relations::{FileId, Relation};
use ryo_symbols::Dictionary;
use ryo_table::TableFill;

/// A file's share of cross-file project data, built once per selected layout.
pub trait ProjectTables: Sync {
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
    // ignore: idiomatic.arch/no-lint-suppressions - engine/api.txt:271 mandates the 9-argument ProjectTables::file_tables signature
    #[expect(
        clippy::too_many_arguments,
        reason = "ProjectTables::file_tables contract in engine/api.txt requires these eight file-visit arguments."
    )]
    fn file_tables<W>(
        &self,
        file: FileId,
        path: SourcePath<'_>,
        // ignore: idiomatic.arch/no-dyn-trait - ProjectTables::file_tables observe parameter mandated by engine/api.txt:271
        observe: &dyn FileProject,
        notes: &Bytes,
        language: FileLanguage,
        wanted: &[Relation],
        words: &mut Dictionary,
        fills: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill;
}
