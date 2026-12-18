// ignore: idiomatic.arch/file-length - Cohesive cross-file readiness, closed-plan scope verification, path resolution, and candidate location service combining ReadinessService, PerFileLocators, and LocateCache.
//! Request readiness, withheld checks, path validation, closed plan verification, Decision 22
//! candidate span placement, and per-file `LocateCache` operations.
use super::interface::{CandidateServicePort, ReadinessCheckServicePort, ReadinessServicePort};
use super::types::{
    CachedDiskSource, CutPresence, FrontierTarget, LocateCache, PerFileLocators, ReadinessPolicies,
    ReadinessRequest, ReadinessVerdict,
};
use crate::answers::types::AnswerPlace;
use crate::completeness::types::{IncompleteRead, IncompleteScope};
use crate::cross_file::concepts::framing::types::FileSource;
use crate::cross_file::concepts::joined::types::FrontierSlotKey;
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::concepts::last_reader::types::RetainedSlot;
use crate::cross_file::constants::{
    LOCATE_DISK_BYTE_BUDGET, MSG_ABSENT_FILE, MSG_DUPLICATE_ADMITTED_PATH, MSG_REVERSED_SPAN,
    MSG_UNDECLARED_PATH_PREFIX, MSG_UNVERIFIED_SCOPE_PREFIX, MSG_WITHHELD_SKIPPED, NULL_WORD,
};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{
    CollectedPartial, CrossFilePartial, CrossFilePoint, OwnedCutFrontier, PartialPlace, RequestFile,
};
use crate::scan::types::{PartialRead, PartialTarget};
use crate::source_read::interface::SourceReadServicePort;
use crate::source_read::types::ProjectSource;
use std::collections::hash_map::Entry;
use std::fmt::{Debug, Formatter, Result as FmtResult};

use crate::scan::errors::{FileRefusal, PartialCause, ProjectRefusal};
use crate::scan::types::FileBytes;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::{ByteSlice, Bytes, FilePath, SourcePath, ToolMessage};
use ryo_operators::operator_catalog::{
    interface::OperatorCatalogServicePort as OperatorCatalog,
    types::{OperatorCall, OperatorName, OperatorWord},
};
use ryo_operators::prepare::types::{PreparedNode, PreparedProgram};
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::{
    bind::types::BoundEmit,
    load::types::{ProgramBasesView, RuleCoverage},
};
use ryo_relations::catalog::{
    interface::CatalogServicePort as Catalog, schema::FilesystemFile, types::NameRef,
};
use ryo_relations::cells::{interface::RelationsItem as _, types::FileId};
use ryo_relations::{description::types::RelationName, row_writer::types::Missing};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::{
    schema::Shape,
    types::{ByteSpan, CellKind, CellWord, Count, Offset, RowNumber, ShapeColumn},
};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::{
    interface::LocateServicePort as Locate,
    types::{Line, LineColumn, Place, PlaceBytes},
};
use std::collections::{BTreeSet, VecDeque};
use std::ops::Deref;

impl<L, I> PerFileLocators<L, I>
where
    L: Locate + Clone,
    I: Instruments,
{
    /// Locates byte `offset` in `file` using `bytes`, cloning `template` and calling `next_file`
    /// once on first visit.
    fn locate(&mut self, file: FileId, bytes: FileBytes<'_>, offset: Offset) -> AnswerPlace {
        let locator = self.per_file.entry(file).or_insert_with(|| {
            let start = self
                .instruments
                .enter(CrossFilePoint::LocateNextFile.into());
            let mut cloned = self.template.clone();
            cloned.next_file();
            self.instruments.leave(start, &[]);
            cloned
        });
        let raw: &[u8] = bytes.into();
        match locator.place_of(PlaceBytes::from(raw), offset) {
            Place::At { line, column } => AnswerPlace { line, column },
            Place::Missing => AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            },
        }
    }
}

impl<L, I> LocateCache<L, I>
where
    L: Locate + Clone,
    I: Instruments,
{
    /// Starts an empty per-file locator cache from `template` and `instruments`.
    pub(crate) fn new(template: L, instruments: I) -> Self {
        Self::with_byte_budget(template, instruments, Count::from(LOCATE_DISK_BYTE_BUDGET))
    }

    /// Starts an empty per-file locator cache with an explicit resident disk-byte eviction budget.
    pub(crate) fn with_byte_budget(template: L, instruments: I, byte_budget: Count) -> Self {
        Self {
            locators: PerFileLocators {
                template,
                per_file: FxHashMap::default(),
                instruments,
            },
            on_disk_bytes: FxHashMap::default(),
            on_disk_order: VecDeque::new(),
            on_disk_bytes_total: Count::from(0_usize),
            on_disk_byte_budget: byte_budget,
        }
    }

    /// Evicts oldest resident `CachedDiskSource::Bytes` entries until adding `incoming_len`
    /// fits within `on_disk_byte_budget` (or no prior entries remain), then records `loaded`.
    fn cache_disk_bytes(&mut self, file_id: FileId, loaded: Bytes) {
        let incoming_len = <&[u8]>::from(ByteSlice::from(&loaded)).len();
        let budget = usize::from(self.on_disk_byte_budget);
        let mut total = usize::from(self.on_disk_bytes_total);
        while total.saturating_add(incoming_len) > budget {
            let Some(evict_id) = self.on_disk_order.pop_front() else {
                break;
            };
            if let Some(CachedDiskSource::Bytes(old)) = self.on_disk_bytes.remove(&evict_id) {
                total = total.saturating_sub(<&[u8]>::from(ByteSlice::from(&old)).len());
            }
        }
        let _prev = self
            .on_disk_bytes
            .insert(file_id, CachedDiskSource::Bytes(loaded));
        self.on_disk_order.push_back(file_id);
        self.on_disk_bytes_total = Count::from(total.saturating_add(incoming_len));
    }

    /// Locates byte `offset` in `file` using `bytes`, calling `next_file` once on first visit.
    #[cfg(test)]
    pub(crate) fn locate(
        &mut self,
        file: FileId,
        bytes: FileBytes<'_>,
        offset: Offset,
    ) -> AnswerPlace {
        self.locators.locate(file, bytes, offset)
    }
}
/// Borrowed candidate-location writer binding a [`ReadinessService`] owner, store, source reader,
/// and per-file locator cache.
pub(super) struct CandidateWriter<'a, P, S, Src, L, K> {
    /// Owning readiness service supplying instrumentation.
    owner: &'a P,
    /// Worker store holding the candidate table.
    store: &'a S,
    /// Resident or on-disk source byte reader.
    observe: &'a Src,
    /// Per-file locator and disk byte cache.
    cache: &'a mut LocateCache<L, K>,
}

/// Borrowed readiness check reader binding a [`ReadinessService`] owner and live handover retention.
pub(super) struct ReadinessCheckReader<'a, P, R> {
    /// Owning readiness service supplying catalog policies.
    owner: &'a P,
    /// Retained cut frontiers and carried blocks.
    retention: &'a R,
}

impl<'a, O, S, Src, L, K> From<(&'a O, (&'a S, &'a Src), &'a mut LocateCache<L, K>)>
    for CandidateWriter<'a, O, S, Src, L, K>
{
    fn from(
        (owner, (store, observe), cache): (&'a O, (&'a S, &'a Src), &'a mut LocateCache<L, K>),
    ) -> Self {
        Self {
            owner,
            store,
            observe,
            cache,
        }
    }
}

/// Collects span columns used in `emit` in deterministic validation order.
fn collect_span_columns(columns: &[ShapeColumn], emit: &BoundEmit) -> Vec<ColumnNumber> {
    let mut span_cols = Vec::with_capacity(emit.key.len() + 1_usize);
    for &key_col in &emit.key {
        let idx = usize::try_from(u32::from(key_col)).unwrap_or(usize::MAX);
        if columns
            .get(idx)
            .is_some_and(|col| col.kind == CellKind::Span)
        {
            span_cols.push(key_col);
        }
    }
    let subj_idx = usize::try_from(u32::from(emit.subject)).unwrap_or(usize::MAX);
    if columns.get(subj_idx).map(|col| col.kind) == Some(CellKind::Span)
        && !span_cols.contains(&emit.subject)
    {
        span_cols.push(emit.subject);
    }
    span_cols
}

/// Validates that a span cell does not have `end < start`.
fn validate_span_cell(cell: CellWord, absent_span: CellWord) -> Result<(), FileRefusal> {
    let raw = u64::from(cell);
    if raw == NULL_WORD || raw == u64::from(absent_span) {
        return Ok(());
    }
    let start = raw >> 32_u32;
    let end = raw & u64::from(u32::MAX);
    if end < start {
        return Err(FileRefusal::Answer(ToolMessage::from(
            MSG_REVERSED_SPAN.to_owned(),
        )));
    }
    Ok(())
}

impl<C, A, I, Cat, Op, S: Tables, Src: SourceReadServicePort, L: Locate + Clone, K: Instruments>
    CandidateServicePort<S>
    for CandidateWriter<'_, ReadinessService<ReadinessPolicies<C, A, I>>, S, Src, L, K>
where
    C: Deref<Target = Cat> + Send + Sync,
    A: Deref<Target = Op> + Send + Sync,
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    fn locate_emit_candidates(
        self,
        table: &S::Table,
        shape: &Shape,
        emit: &BoundEmit,
        file_sources: &FxHashMap<FileId, FileSource<'_>>,
    ) -> Result<Vec<AnswerPlace>, FileRefusal> {
        let Self {
            owner,
            store,
            observe,
            cache,
        } = self;
        let kit = &owner.policies.instruments;
        let loc_start = kit.enter(CrossFilePoint::Locate.into());
        let located = (|| {
            let columns = Shape::as_ref(shape);
            let absent_span = CellWord::from(
                (u64::from(u32::from(ByteSpan::NO_SPAN.start)) << 32_u32)
                    | u64::from(u32::from(ByteSpan::NO_SPAN.end)),
            );
            let reader = store.read(table);
            let row_count = usize::from(reader.rows());
            let subj_idx = usize::try_from(u32::from(emit.subject)).unwrap_or(usize::MAX);
            let subj_kind = columns.get(subj_idx).map(|col| col.kind);
            let span_cols = collect_span_columns(columns, emit);

            let mut places = Vec::with_capacity(row_count);
            for row_idx in 0_usize..row_count {
                let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                for &col in &span_cols {
                    validate_span_cell(reader.cell(rn, col), absent_span)?;
                }
                let subj_file = subject_file_of(subj_kind, reader.cell(rn, emit.subject));

                let mut answer_loc = AnswerPlace {
                    line: Line::from(0_u32),
                    column: LineColumn::from(0_u32),
                };
                if let Some(file_id) = subj_file
                    && let Some(&source) = file_sources.get(&file_id)
                {
                    if let FileSource::OnDisk(path) = source
                        && let Entry::Vacant(slot) = cache.on_disk_bytes.entry(file_id)
                    {
                        match observe.read_bytes(path) {
                            ProjectSource::Bytes(bytes) => cache.cache_disk_bytes(file_id, bytes),
                            ProjectSource::Unavailable => {
                                let _stored = slot.insert(CachedDiskSource::Unavailable);
                            }
                        }
                    }
                    let bytes_opt = match source {
                        FileSource::Resident(bytes) => Some(bytes),
                        FileSource::OnDisk(_) => match cache.on_disk_bytes.get(&file_id) {
                            Some(CachedDiskSource::Bytes(loaded)) => {
                                Some(FileBytes::from(<&[u8]>::from(ByteSlice::from(loaded))))
                            }
                            Some(CachedDiskSource::Unavailable) | None => None,
                        },
                    };
                    if let Some(bytes) = bytes_opt {
                        let raw_bytes: &[u8] = bytes.into();
                        for &col in &span_cols {
                            let raw = u64::from(reader.cell(rn, col));
                            if raw == NULL_WORD || raw == u64::from(absent_span) {
                                continue;
                            }
                            let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
                            let end =
                                usize::try_from(raw & u64::from(u32::MAX)).unwrap_or(usize::MAX);
                            if end <= raw_bytes.len() {
                                answer_loc =
                                    cache.locators.locate(file_id, bytes, Offset::from(start));
                                break;
                            }
                        }
                    }
                }
                places.push(answer_loc);
            }
            Ok(places)
        })();
        let rows_len = located.as_ref().map_or(0_usize, Vec::len);
        kit.leave(
            loc_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(rows_len).unwrap_or(u64::MAX)),
            }],
        );
        located
    }
}

/// Extracts the subject [`FileId`] from a `File` or `Node` cell word, or `None` when null/other.
fn subject_file_of(subj_kind: Option<CellKind>, subj_word: CellWord) -> Option<FileId> {
    let subj_raw = u64::from(subj_word);
    if subj_raw == NULL_WORD {
        return None;
    }
    match subj_kind {
        Some(CellKind::File) => match u32::try_from(subj_raw) {
            Ok(raw_id) => Some(FileId::from(raw_id)),
            Err(_) => None,
        },
        Some(CellKind::Node) => match u32::try_from(subj_raw >> 32_u32) {
            Ok(raw_id) => Some(FileId::from(raw_id)),
            Err(_) => None,
        },
        _ => None,
    }
}

/// Formats the undeclared-path refusal using the path string itself.
fn undeclared_path_refusal(path: SourcePath<'_>) -> FileRefusal {
    let text = path.as_ref();
    FileRefusal::Project(ProjectRefusal::from(format!(
        "{MSG_UNDECLARED_PATH_PREFIX}{text}"
    )))
}

/// Whether an operator step depends on any incomplete input during closed plan validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputCertainty {
    /// All upstream inputs are complete.
    Certain,
    /// At least one upstream input is incomplete.
    Uncertain,
}

/// Named incomplete relation paired with the scope where rows may be missing.
struct IncompleteNamed {
    /// Relation name matched against program base inputs.
    name: RelationName,
    /// File or repository scope of the partial evidence.
    scope: IncompleteScope,
}

/// Whether every listed file in a cut rule was syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AllSkipped {
    /// At least one listed file was not syntax-rejected.
    No,
    /// Every listed file was syntax-rejected; the rule is withheld.
    Yes,
}

/// Syntax-rejected paths collected from cut frontiers together with the all-skipped verdict.
struct FrontierReadiness {
    /// Sorted, deduplicated paths skipped for syntax errors.
    skipped: Vec<FilePath>,
    /// Whether every listed file was skipped.
    all_skipped: AllSkipped,
}

/// Sub-service owning the injected relation and operator catalogs for evaluating request readiness,
/// closed plan scope verification, and withheld verdicts.
#[derive(Debug)]
pub(super) struct ReadinessService<P> {
    /// Selected catalogs and recorder.
    policies: P,
}

impl<C, A, I, Cat, Op> ReadinessService<ReadinessPolicies<C, A, I>>
where
    C: Deref<Target = Cat> + Send + Sync,
    A: Deref<Target = Op> + Send + Sync,
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    /// Select operator semantics and locator instrumentation.
    pub(super) const fn new(relations: C, operators: A, instruments: I) -> Self {
        Self {
            policies: ReadinessPolicies {
                relations,
                operators,
                instruments,
            },
        }
    }

    /// Returns the query word of an operator call when it is unverified in cross-file scope under
    /// `certainty`, or `None` when verified.
    fn unverified_operator_word(
        &self,
        call: &OperatorCall,
        certainty: InputCertainty,
    ) -> Option<OperatorWord<'static>> {
        let name = self.policies.operators.name(call);
        let unverified = match name {
            OperatorName::Order | OperatorName::SubtreeClass => {
                certainty == InputCertainty::Uncertain
            }
            OperatorName::FitsRendered
            | OperatorName::Follow
            | OperatorName::GroupOrdinal
            | OperatorName::OrderedDfs
            | OperatorName::OrderedMatch
            | OperatorName::Prefixes
            | OperatorName::RenderSyntax
            | OperatorName::SourceMatches
            | OperatorName::Worklist => true,
            OperatorName::Antijoin
            | OperatorName::AsOf
            | OperatorName::Axis
            | OperatorName::Base
            | OperatorName::Capture
            | OperatorName::Closure
            | OperatorName::Cycles
            | OperatorName::Difference
            | OperatorName::Extend
            | OperatorName::GroupCount
            | OperatorName::GroupDigest
            | OperatorName::GroupMax
            | OperatorName::GroupMin
            | OperatorName::Intersection
            | OperatorName::Join
            | OperatorName::Project
            | OperatorName::Rank
            | OperatorName::Replace
            | OperatorName::Rows
            | OperatorName::Select
            | OperatorName::SpanBetween
            | OperatorName::SpanBounds
            | OperatorName::Union
            | OperatorName::Words => false,
        };
        unverified.then(|| self.policies.operators.word(name))
    }

    /// Returns the catalog name of `filesystem.file` from the injected catalog.
    fn filesystem_file_name(&self) -> NameRef<'static> {
        self.policies.relations.name(FilesystemFile::RELATION)
    }

    /// Appends project-scope partials read by `coverage` into `partial` and `incomplete_names`.
    fn collect_project_partials(
        &self,
        coverage: &RuleCoverage,
        pop_partials: &[CollectedPartial],
        path_ids: &FxHashMap<FilePath, FileId>,
        partial: &mut Vec<CrossFilePartial>,
        incomplete_names: &mut Vec<IncompleteNamed>,
    ) {
        for item in pop_partials {
            let rel_name: &str = self.policies.relations.name(item.relation).into();
            if !coverage.reads.iter().any(|read| read.as_ref() == rel_name) {
                continue;
            }
            partial.push(CrossFilePartial {
                at: item.at.clone(),
                read: PartialRead {
                    relation: item.relation.into(),
                    cause: item.cause.clone(),
                    lacking: item.lacking,
                },
            });
            let scope = match &item.at {
                PartialPlace::Repository => IncompleteScope::Repository,
                PartialPlace::File(path) => path_ids
                    .get(path)
                    .map_or(IncompleteScope::Repository, |&id| IncompleteScope::File(id)),
            };
            incomplete_names.push(IncompleteNamed {
                name: RelationName::from(rel_name.to_owned()),
                scope,
            });
        }
    }

    /// Records partial diagnostics or syntax skips for one live cut frontier entry.
    fn record_frontier_readiness(
        &self,
        frontier: &OwnedCutFrontier,
        target: &FrontierTarget<'_>,
        partial: &mut Vec<CrossFilePartial>,
        incomplete_names: &mut Vec<IncompleteNamed>,
        skipped: &mut Vec<FilePath>,
    ) -> Result<(), FileRefusal> {
        match frontier {
            OwnedCutFrontier::Rows {
                partial: file_parts,
                ..
            }
            | OwnedCutFrontier::Empty {
                partial: file_parts,
            } => {
                if file_parts.is_empty() {
                    return Ok(());
                }
                let path = FilePath::from(target.path.as_ref().to_owned());
                let scope = target
                    .path_ids
                    .get(&path)
                    .map_or(IncompleteScope::File(target.file_id), |&id| {
                        IncompleteScope::File(id)
                    });
                for part in file_parts {
                    partial.push(CrossFilePartial {
                        at: PartialPlace::File(path.clone()),
                        read: part.clone(),
                    });
                    let rel_name = match PartialTarget::from(&part.relation) {
                        PartialTarget::Catalog(rel) => RelationName::from(
                            <&str>::from(self.policies.relations.name(rel)).to_owned(),
                        ),
                        PartialTarget::Named(name) => name.clone(),
                    };
                    incomplete_names.push(IncompleteNamed {
                        name: rel_name,
                        scope,
                    });
                }
            }
            OwnedCutFrontier::SyntaxRejected => {
                skipped.push(FilePath::from(target.path.as_ref().to_owned()));
            }
            OwnedCutFrontier::Refused(refusal) => return Err(refusal.clone()),
        }
        Ok(())
    }
}

impl<'a, O, R> From<(&'a O, &'a R)> for ReadinessCheckReader<'a, O, R> {
    fn from((owner, retention): (&'a O, &'a R)) -> Self {
        Self { owner, retention }
    }
}

impl<C, A, I, Cat, Op> ReadinessServicePort for ReadinessService<ReadinessPolicies<C, A, I>>
where
    C: Deref<Target = Cat> + Send + Sync,
    A: Deref<Target = Op> + Send + Sync,
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    type Candidates<
        'a,
        S: Tables + 'a,
        O: SourceReadServicePort + 'a,
        L: Locate + Clone + 'a,
        K: Instruments + 'a,
    >
        = CandidateWriter<'a, Self, S, O, L, K>
    where
        Self: 'a;
    type Check<'a, S: Tables + 'a, R: HandoverRetentionServicePort<S> + 'a>
        = ReadinessCheckReader<'a, Self, R>
    where
        Self: 'a;
    fn resolve_admitted_paths(
        &self,
        files: &[RequestFile<'_>],
        inventory: &[FilePath],
        inventory_numbers: &[FileId],
    ) -> Result<Vec<FileId>, FileRefusal> {
        let mut admitted = Vec::with_capacity(files.len());
        let mut seen = BTreeSet::new();
        for file in files {
            let path = SourcePath::from(file);
            let Ok(slot) = inventory.binary_search_by(|inv| inv.as_ref().cmp(path.as_ref())) else {
                return Err(undeclared_path_refusal(path));
            };
            let Some(&num) = inventory_numbers.get(slot) else {
                return Err(undeclared_path_refusal(path));
            };
            if !seen.insert(num) {
                return Err(FileRefusal::Project(ProjectRefusal::from(
                    MSG_DUPLICATE_ADMITTED_PATH.to_owned(),
                )));
            }
            admitted.push(num);
        }
        Ok(admitted)
    }

    fn validate_closed_plan(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        carried_nodes: &FxHashSet<PlanNodeId>,
        incomplete: &[IncompleteRead],
    ) -> Result<(), FileRefusal> {
        let mut demanded = Vec::new();
        let mut visited = FxHashSet::default();
        let mut stack = vec![(root, false)];
        while let Some((node, done)) = stack.pop() {
            if done {
                demanded.push(node);
                continue;
            }
            if !visited.insert(node) {
                continue;
            }
            stack.push((node, true));
            if carried_nodes.contains(&node) {
                continue;
            }
            for &src in PreparedNode::from((plan, node)).inputs {
                if !visited.contains(&src) {
                    stack.push((src, false));
                }
            }
        }

        let mut uncertain: FxHashSet<PlanNodeId> =
            incomplete.iter().map(|item| item.input).collect();
        for node in demanded {
            let node_inputs = PreparedNode::from((plan, node)).inputs;
            if node_inputs.iter().any(|src| uncertain.contains(src)) {
                let _ins = uncertain.insert(node);
            }
            if carried_nodes.contains(&node) {
                continue;
            }
            let call = PreparedNode::from((plan, node)).call;
            let certainty = if uncertain.contains(&node) {
                InputCertainty::Uncertain
            } else {
                InputCertainty::Certain
            };
            if let Some(word) = self.unverified_operator_word(call, certainty) {
                let text: &str = word.into();
                return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                    "{MSG_UNVERIFIED_SCOPE_PREFIX}{text}"
                ))));
            }
        }
        Ok(())
    }
}

impl<C, A, I, Cat, Op, S: Tables, R: HandoverRetentionServicePort<S>> ReadinessCheckServicePort<S>
    for ReadinessCheckReader<'_, ReadinessService<ReadinessPolicies<C, A, I>>, R>
where
    C: Deref<Target = Cat> + Send + Sync,
    A: Deref<Target = Op> + Send + Sync,
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    fn prepare_request_readiness(
        &self,
        req: &ReadinessRequest<'_, S>,
    ) -> Result<ReadinessVerdict, FileRefusal> {
        let mut partial = Vec::new();
        let mut incomplete_names: Vec<IncompleteNamed> = Vec::new();
        if let Some(pop) = req.population {
            self.owner.collect_project_partials(
                req.coverage,
                &pop.partials,
                &req.joined.path_ids,
                &mut partial,
                &mut incomplete_names,
            );
        }

        let fs_name: &str = self.owner.filesystem_file_name().into();
        let fs_relation = RelationName::from(fs_name.to_owned());
        if req.files.is_empty()
            && !req.inventory.is_empty()
            && req.cut_presence == CutPresence::Split
        {
            return Ok(build_withheld_inventory_verdict(
                &fs_relation,
                req.inventory,
                partial,
            ));
        }

        let skipped = if req.cut_presence == CutPresence::Split {
            let mut skipped = Vec::new();
            for req_file in req.files {
                let file_id = *req_file.as_ref();
                let key = FrontierSlotKey {
                    file: file_id,
                    binding: req.binding,
                    request: req.request,
                };
                let RetainedSlot::Live(frontier) = self.retention.frontier(key) else {
                    continue;
                };
                self.owner.record_frontier_readiness(
                    frontier.as_ref(),
                    &FrontierTarget {
                        file_id,
                        path: SourcePath::from(req_file),
                        path_ids: &req.joined.path_ids,
                    },
                    &mut partial,
                    &mut incomplete_names,
                    &mut skipped,
                )?;
            }
            let frontier_state =
                finalize_frontier_readiness(&fs_relation, req.files, skipped, &mut partial);
            if frontier_state.all_skipped == AllSkipped::Yes {
                return Ok(ReadinessVerdict::Withheld {
                    partial,
                    skipped: frontier_state.skipped,
                });
            }
            frontier_state.skipped
        } else {
            Vec::new()
        };

        if req.cut_presence == CutPresence::Uncut
            && req
                .coverage
                .reads
                .iter()
                .any(|read| read.as_ref() == fs_name)
        {
            append_absent_uncut_partials(&fs_relation, req.files, &mut partial);
        }

        let bases = ProgramBasesView::from((req.programs, req.rule))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?;
        let mut incomplete = Vec::new();
        for item in incomplete_names {
            for base in bases {
                if base.name == item.name {
                    incomplete.push(IncompleteRead {
                        input: base.node,
                        scope: item.scope,
                    });
                }
            }
        }

        Ok(ReadinessVerdict::Ready {
            partial,
            skipped,
            incomplete,
        })
    }
}

/// Builds one file-scoped partial entry for `fs_relation` with `cause`.
fn named_file_partial(
    path: FilePath,
    fs_relation: &RelationName,
    cause: &PartialCause,
) -> CrossFilePartial {
    CrossFilePartial {
        at: PartialPlace::File(path),
        read: PartialRead {
            relation: fs_relation.clone().into(),
            cause: cause.clone(),
            lacking: Missing::Any,
        },
    }
}

/// Builds a withheld verdict reporting each missing inventory path for empty split requests.
fn build_withheld_inventory_verdict(
    fs_relation: &RelationName,
    inventory: &[FilePath],
    mut partial: Vec<CrossFilePartial>,
) -> ReadinessVerdict {
    let cause = PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned());
    let mut withheld_partials = Vec::with_capacity(inventory.len() + partial.len());
    for inv_path in inventory {
        withheld_partials.push(named_file_partial(inv_path.clone(), fs_relation, &cause));
    }
    withheld_partials.append(&mut partial);
    ReadinessVerdict::Withheld {
        partial: withheld_partials,
        skipped: Vec::new(),
    }
}

/// Appends absent-file partial diagnostics once per absent request file for uncut rules reading `filesystem.file`.
fn append_absent_uncut_partials(
    fs_relation: &RelationName,
    files: &[RequestFile<'_>],
    partial: &mut Vec<CrossFilePartial>,
) {
    let cause = PartialCause::from(MSG_ABSENT_FILE.to_owned());
    for req_file in files {
        if let RequestFile::Absent { path, .. } = req_file {
            let already_reported = partial.iter().any(|entry| match &entry.at {
                PartialPlace::File(existing) => existing.as_ref() == path.as_ref(),
                PartialPlace::Repository => false,
            });
            if !already_reported {
                partial.push(named_file_partial(
                    FilePath::from(path.as_ref().to_owned()),
                    fs_relation,
                    &cause,
                ));
            }
        }
    }
}

/// Deduplicates skipped files and records withheld diagnostics if every listed file skipped.
fn finalize_frontier_readiness(
    fs_relation: &RelationName,
    files: &[RequestFile<'_>],
    mut skipped: Vec<FilePath>,
    partial: &mut Vec<CrossFilePartial>,
) -> FrontierReadiness {
    skipped.sort_unstable();
    skipped.dedup();
    let all_skipped = if !files.is_empty()
        && files.iter().all(|req_file| {
            skipped
                .binary_search_by(|skip_path| {
                    skip_path.as_ref().cmp(SourcePath::from(req_file).as_ref())
                })
                .is_ok()
        }) {
        let cause = PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned());
        for path in &skipped {
            partial.push(named_file_partial(path.clone(), fs_relation, &cause));
        }
        AllSkipped::Yes
    } else {
        AllSkipped::No
    };
    FrontierReadiness {
        skipped,
        all_skipped,
    }
}

impl<L, I> Debug for LocateCache<L, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LocateCache))
            .field(stringify!(on_disk_bytes_total), &self.on_disk_bytes_total)
            .finish_non_exhaustive()
    }
}
