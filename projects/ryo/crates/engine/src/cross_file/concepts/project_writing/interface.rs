//! Write validated project rows into worker tables and per-file slices.
use crate::cross_file::concepts::population::types::CollectedPartial;
use crate::cross_file::concepts::population::types::PopulationCatalog;
use crate::cross_file::concepts::population::types::RelationFileSlice;
use crate::cross_file::concepts::population::types::{VisitContext, VisitReadRequest};
use crate::project_tables::types::ProjectFileRead;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_relations::form::interface::FormServicePort;

use crate::cross_file::concepts::project_collect::types::OpenRelation;
use crate::cross_file::concepts::project_collect::types::ProjectRowCollector;
use crate::cross_file::concepts::project_collect::types::SliceFailure;
use crate::scan::errors::FileRefusal;

use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::FilePath;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;

/// Bind each destination to its selected spelling and schema providers.
pub trait ProjectWritingServicePort: Send + Sync + Clone {
    /// Instrumentation used when opening writers.
    type Kit: Instruments;
    /// Recorder for the writer allocation pass.
    fn writing_observer(&self) -> &Self::Kit;
    /// Bind a packed input block and a column sink.
    type Slice<'a, K, W>: From<(&'a Self, (Option<&'a K>, &'a mut W))> + SliceServicePort
    where
        Self: 'a,
        K: StoredRead + 'a,
        W: TableFill + 'a;
    /// Bind the visit's open columns.
    type Visit<'a, O, W, Link, P>: From<(
            &'a Self,
            (
                &'a O,
                &'a mut [W],
                &'a VisitContext<Link>,
                &'a PopulationCatalog,
                &'a P,
            ),
        )> + VisitWriterServicePort
    where
        Self: 'a,
        O: FileProject + 'a,
        W: TableFill + 'a,
        Link: LinkedServicePort + 'a,
        P: FormServicePort + 'a;
    /// Bind an open worker store.
    type Tables<'a, S>: From<(
            &'a Self,
            (&'a mut S, FxHashMap<Relation, OpenRelation<S::Writer>>),
        )> + ProjectTablesWriterServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a;
}
/// Rewrite a packed relation into one file.
pub trait SliceServicePort {
    /// Rewrite file columns and intern symbol columns.
    fn write_packed_slice(
        self,
        kinds: &[CellKind],
        source_words: &FrozenDictionary,
        target_file: FileId,
        words: &mut Dictionary,
    ) -> Count;
}
/// Drain provider rows for a single visit.
pub trait VisitWriterServicePort {
    /// Executes live in-visit `ProjectEngine::file_rows` for one file and drains into `fills`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] on missing inventory path, receipt mismatch, or engine error.
    fn read_visit_tables(
        self,
        req: &VisitReadRequest<'_>,
        words: &mut Dictionary,
        result: &mut ProjectFileRead,
    ) -> Result<Count, FileRefusal>;
}
/// Write all requested project relations into a single worker store.
pub trait ProjectTablesWriterServicePort<S: Tables> {
    /// Materializes staged rows from `collector` into store writers and validates file bounds.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] on unrequested relations or unbound file references.
    fn drain_into_writers(
        &mut self,
        collector: ProjectRowCollector,
        symbols: &Symbols,
        paths: &[FilePath],
        words: &mut Dictionary,
        partials_out: &mut Vec<CollectedPartial>,
    ) -> Result<(), FileRefusal>;
    /// Prepare empty relation writers.
    fn open(&mut self, wanted: &[Relation]);
    /// Reclaim all remaining open writers on failure.
    fn release(self, relations: &[Relation]);
    /// Finish and pack each relation in request order.
    ///
    /// # Errors
    ///
    /// Releases remaining writers and propagates storage errors.
    fn pack_relations(
        self,
        wanted: &[Relation],
    ) -> Result<BTreeMap<Relation, S::Packed>, FileRefusal>;
    /// Slice the finished relations by the unique file column.
    ///
    /// # Errors
    /// Returns the relation or storage failure preventing a valid slice.
    fn slice(
        self,
        kept: &[Relation],
        all_paths: &[FilePath],
    ) -> Result<Vec<RelationFileSlice<S::Packed>>, SliceFailure>;
}
