//! Borrow each worker resource for the duration of a single file or group operation.
use super::types::ExtentBounds;
use super::types::{
    CatalogFillMeta, CatalogSnapshot, EngineFillRequest, EngineFillResult, FillWordState,
    GroupTableCopy, NamedReadBuffers, NamedReadContext, NamedReadResult, PackedHostTable,
    WordTranslationCache,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::ProviderFault;
use crate::scan::types::FileBytes;
use crate::scan::types::HostSource;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::types::FileRelation;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::types::NameRef;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, Count};
use ryo_table::table::types::{ReservedWords, WordMap};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;

/// Worker-level policy for table fills and translation.
pub trait FileRelationsServicePort {
    /// Count complete lines and an optional unterminated last line.
    fn count_lines(&self, bytes: FileBytes<'_>) -> Count;
    /// Validate the current file and its node and byte limits.
    /// # Errors
    /// Returns the first malformed cell in row order.
    fn check_column_extent(
        &self,
        kind: CellKind,
        name: NameRef<'_>,
        cells: impl Iterator<Item = CellWord>,
        bounds: ExtentBounds,
    ) -> Result<(), ProviderFault>;
    /// The scan dictionary implementation.
    type Dictionaries: InternServicePort;
    /// The selected operations for source words.
    fn dictionaries(&self) -> &Self::Dictionaries;
    /// Clears only the per-file own-word suffix while retaining the cached frozen base prefix,
    /// shrinking oversized file-local buffers back to soft caps.
    fn clear_file(&self, cache: &mut WordTranslationCache);
    /// Clears both base and per-file cached translations when the destination run dictionary resets,
    /// shrinking oversized buffers back to soft caps.
    fn clear_all(&self, cache: &mut WordTranslationCache);
    /// Builds the table [`Shape`] of a language-declared [`FileRelation`].
    #[must_use = "Pass the named relation Shape to FileBuffers::prepare before filling."]
    fn named_shape(&self, schema: &FileRelation) -> Shape;
    /// Synchronizes cached translations with `file_dict` and builds an immutable [`WordMap`]
    /// snapshot for one validated fill slot.
    fn snapshot(
        &self,
        cache: &mut WordTranslationCache,
        file_dict: &Dictionary,
        run_dict: &mut Dictionary,
        reserved: &ReservedWords,
    ) -> WordMap;
    /// Bind the selected resources for hostfill operations.
    type Host<'a, T>: From<(&'a Self, &'a mut T)> + HostFillServicePort
    where
        Self: 'a,
        T: TableFillServicePort + 'a;
    /// Bind the selected resources for sharedhost operations.
    type Shared<'a, S, H>: From<(&'a Self, &'a mut S, &'a [H])> + SharedHostServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        H: HostTablesServicePort + 'a;
    #[cfg(test)]
    /// Bind the selected resources for jobhost operations.
    type Job<'a, W, H>: From<(&'a Self, &'a mut W, &'a [H])> + JobHostServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        H: HostTablesServicePort + 'a;
    /// Bind the selected resources for groupcopy operations.
    type Copy<'a, W, S>: From<(&'a Self, &'a mut W, &'a S)> + GroupCopyServicePort<S>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a,
        S: Tables + 'a;
    /// Bind the selected resources for relationwrite operations.
    type Write<'a, W>: From<(&'a Self, &'a mut W)> + RelationWriteServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a;
    /// Bind the selected resources for namedread operations.
    type Named<'a, W, F>: From<(&'a Self, &'a mut W, &'a mut F)> + NamedReadServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        F: FactAccess + 'a;
}
/// Bind the selected resources for hostfill operations.
pub trait HostFillServicePort {
    /// Fill the selected host columns with this worker's dictionary numbering.
    ///
    /// # Errors
    /// Propagates a host refusal or rejects a malformed column.
    fn fill_host<'a>(
        &mut self,
        columns: Result<
            impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'a>>>,
            FileRefusal,
        >,
        words: &mut Dictionary,
    ) -> Result<(), FileRefusal>;
}
/// Bind the selected resources for sharedhost operations.
pub trait SharedHostServicePort<S: Tables> {
    /// Materializes and packs each unique [`HostSource`] in `referenced` once into sendable
    /// `S::Packed` tables, interning text into `words` so every worker shares exact `TextId`s and
    /// cell buffers without repeating `HostTablesServicePort::columns`.
    fn fill_shared_host_tables(
        &mut self,
        referenced: &[HostSource],
        words: &mut Dictionary,
    ) -> BTreeMap<HostSource, Result<PackedHostTable<S::Packed>, FileRefusal>>;
}
#[cfg(test)]
/// Bind the selected resources for jobhost operations.
pub trait JobHostServicePort<S: Tables> {
    /// Fills only the [`HostSource`] tables referenced by this worker job, retaining per-source
    /// refusals for dependent bindings without aborting unrelated bindings.
    fn fill_job_host_tables(
        &mut self,
        referenced: &[HostSource],
        words: &mut Dictionary,
    ) -> BTreeMap<HostSource, Result<S::Table, FileRefusal>>;
}
/// Bind the selected resources for groupcopy operations.
pub trait GroupCopyServicePort<S: Tables> {
    /// Copies an already-filled table into another group's buffers, translating `Symbol` cells
    /// from the source group's dictionary into the destination group's dictionary without re-filling.
    #[must_use = "Store the translated table in the destination group's cache or named table map."]
    fn copy_table_across_groups(
        &mut self,
        copy: &GroupTableCopy<'_, S::Table>,
        dst_dict: &mut Dictionary,
    ) -> S::Table;
}
/// Bind the selected resources for relationwrite operations.
pub trait RelationWriteServicePort<S: Tables> {
    /// Validates a validated catalog relation fill, binding symbol words on the first nonempty `Symbol`
    /// column and preserving interning before any subsequent extent fault.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Provider`] when any `Node`, `Span`, or `File` column violates `bounds`.
    fn validate_and_bind_catalog_fill(
        &mut self,
        catalog: &CatalogSnapshot,
        meta: &CatalogFillMeta<'_>,
        slot: &S::Validated,
        words: &mut FillWordState<'_>,
    ) -> Result<S::Table, FileRefusal>;
    /// Synthesizes one built-in engine filesystem relation for the visited file.
    fn fill_engine_relation(
        &mut self,
        catalog: &CatalogSnapshot,
        req: EngineFillRequest<'_>,
        run_words: &mut Dictionary,
    ) -> EngineFillResult<S::Table>;
}
/// Bind the selected resources for namedread operations.
pub trait NamedReadServicePort<S: Tables> {
    /// Reads all surviving language-declared named relations once in name order, retaining separate
    /// results, errors, and partials per schema.
    fn read_named_tables(
        &mut self,
        ctx: &NamedReadContext<'_>,
        state: &mut NamedReadBuffers<'_>,
    ) -> NamedReadResult<S::Table>;
}
