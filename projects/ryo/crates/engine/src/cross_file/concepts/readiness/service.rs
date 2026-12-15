//! Request readiness, withheld checks, path validation, closed plan verification, Decision 22
//! candidate span placement, and per-file `LocateCache` operations.

use super::types::{
    CachedDiskSource, CutPresence, LocateCache, PerFileLocators, ReadinessRequest, ReadinessVerdict,
};
use crate::cross_file::concepts::framing::types::FileSource;
use crate::cross_file::concepts::joined::types::{
    FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::concepts::source_read::interface::CrossFileSource;
use crate::cross_file::concepts::source_read::types::ProjectSource;
use crate::cross_file::constants::{
    LOCATE_DISK_BYTE_BUDGET, MSG_ABSENT_FILE, MSG_DUPLICATE_ADMITTED_PATH, MSG_REVERSED_SPAN,
    MSG_UNDECLARED_PATH_PREFIX, MSG_UNVERIFIED_SCOPE_PREFIX, MSG_WITHHELD_SKIPPED, NULL_WORD,
};
use crate::cross_file::types::{
    CrossFileCount, CrossFilePartial, CrossFilePoint, PartialPlace, RequestFile,
};
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::completeness::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead};
use crate::scan::errors::{FileRefusal, PartialCause, ProjectRefusal};
use crate::scan::types::{FileBytes, RequestPlace};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{FilePath, SourcePath, ToolMessage};
use ryo_operators::{
    FileBuffers, OperatorCall, OperatorCatalog, OperatorName, OperatorWord, PlanNodeId,
    PreparedProgram,
};
use ryo_programs::{BoundEmit, RuleCoverage};
use ryo_relations::{
    ryo_table::table::types::ByteSpan::NO_SPAN, catalog::interface::Catalog, catalog::interface::RelationsItem as _,
    catalog::types::FilesystemFile, catalog::types::NameRef, cells::types::FileId,
    description::types::RelationName, row_writer::types::Missing,
};
use ryo_table::{table::{types::{CellKind, CellWord, Count, Offset, RowNumber}, schema::Shape}, stored_read::interface::StoredReadServicePort as _, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::locate::{types::{Line, LineColumn, Place, PlaceBytes}, interface::LocateServicePort as Locate};
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

impl<L, I> PerFileLocators<L, I>
where
    L: Locate + Clone,
    I: Instruments,
{
    /// Locates byte `offset` in `file` using `bytes`, cloning `template` and calling `next_file`
    /// once on first visit.
    pub(crate) fn locate(
        &mut self,
        file: FileId,
        bytes: FileBytes<'_>,
        offset: Offset,
    ) -> AnswerPlace {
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

    /// Ensures `file_id` has an entry in `on_disk_bytes`, reading once via `observe` if uncached.
    fn ensure_disk_source<O>(&mut self, file_id: FileId, path: SourcePath<'_>, observe: &O)
    where
        O: CrossFileSource,
    {
        if self.on_disk_bytes.contains_key(&file_id) {
            return;
        }
        match observe.read_bytes(path) {
            ProjectSource::Bytes(loaded) => self.cache_disk_bytes(file_id, loaded),
            ProjectSource::Unavailable => {
                let _prev = self
                    .on_disk_bytes
                    .insert(file_id, CachedDiskSource::Unavailable);
            }
        }
    }

    /// Evicts oldest resident `CachedDiskSource::Bytes` entries until adding `incoming_len`
    /// fits within `on_disk_byte_budget` (or no prior entries remain), then records `loaded`.
    fn cache_disk_bytes(&mut self, file_id: FileId, loaded: ryo_language::Bytes) {
        let incoming_len = <&[u8]>::from(loaded.as_slice()).len();
        let budget = usize::from(self.on_disk_byte_budget);
        let mut total = usize::from(self.on_disk_bytes_total);
        while total.saturating_add(incoming_len) > budget {
            let Some(evict_id) = self.on_disk_order.pop_front() else {
                break;
            };
            if let Some(CachedDiskSource::Bytes(old)) = self.on_disk_bytes.remove(&evict_id) {
                total = total.saturating_sub(<&[u8]>::from(old.as_slice()).len());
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

    /// Validates and locates every candidate row of `table` according to Decision 22:
    /// rejects reversed spans first (even on candidates discarded by deduplication), tries key spans
    /// in order then subject span, skips spans ending beyond file bytes, and defaults to `(0, 0)`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Answer`] if any span cell has `end < start`.
    pub(crate) fn locate_emit_candidates<S, O>(
        &mut self,
        buffers: &mut FileBuffers<S>,
        table: &S::Table,
        shape: &Shape,
        emit: &BoundEmit,
        file_sources: &FxHashMap<FileId, FileSource<'_>>,
        observe: &O,
    ) -> Result<Vec<AnswerPlace>, FileRefusal>
    where
        S: Tables,
        O: CrossFileSource,
    {
        let loc_start = self
            .locators
            .instruments
            .enter(CrossFilePoint::Locate.into());
        let located = self.candidate_places(buffers, table, shape, emit, file_sources, observe);
        let rows_len = located.as_ref().map_or(0_usize, Vec::len);
        self.locators.instruments.leave(
            loc_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(rows_len).unwrap_or(u64::MAX)),
            }],
        );
        located
    }

    /// Resolve spans in candidate order before the caller deduplicates them.
    fn candidate_places<S, O>(
        &mut self,
        buffers: &mut FileBuffers<S>,
        table: &S::Table,
        shape: &Shape,
        emit: &BoundEmit,
        file_sources: &FxHashMap<FileId, FileSource<'_>>,
        observe: &O,
    ) -> Result<Vec<AnswerPlace>, FileRefusal>
    where
        S: Tables,
        O: CrossFileSource,
    {
        let columns = ryo_table::table::schema::Shape::as_ref(shape);
        let absent_span =
            (u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.start)) << 32_u32) | u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.end));
        let reader = ryo_operators::run::service::read(buffers, table);
        let row_count = usize::from(reader.rows());
        let subj_idx = usize::try_from(u32::from(emit.subject)).unwrap_or(usize::MAX);
        let subj_kind = columns.get(subj_idx).map(|col| col.kind);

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
        if subj_kind == Some(CellKind::Span) && !span_cols.contains(&emit.subject) {
            span_cols.push(emit.subject);
        }

        let mut places = Vec::with_capacity(row_count);
        for row_idx in 0_usize..row_count {
            let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
            for &col in &span_cols {
                let raw = u64::from(reader.cell(rn, col));
                if raw == NULL_WORD || raw == absent_span {
                    continue;
                }
                let start = raw >> 32_u32;
                let end = raw & u64::from(u32::MAX);
                if end < start {
                    return Err(FileRefusal::Answer(ToolMessage::from(
                        MSG_REVERSED_SPAN.to_owned(),
                    )));
                }
            }

            let subj_file = subject_file_of(subj_kind, reader.cell(rn, emit.subject));

            let mut answer_loc = AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            };
            if let Some(file_id) = subj_file
                && let Some(&source) = file_sources.get(&file_id)
            {
                if let FileSource::OnDisk(path) = source {
                    self.ensure_disk_source(file_id, path, observe);
                }
                let bytes_opt = match source {
                    FileSource::Resident(bytes) => Some(bytes),
                    FileSource::OnDisk(_) => match self.on_disk_bytes.get(&file_id) {
                        Some(CachedDiskSource::Bytes(loaded)) => {
                            Some(FileBytes::from(<&[u8]>::from(loaded.as_slice())))
                        }
                        Some(CachedDiskSource::Unavailable) | None => None,
                    },
                };
                if let Some(bytes) = bytes_opt {
                    let raw_bytes: &[u8] = bytes.into();
                    for &col in &span_cols {
                        let raw = u64::from(reader.cell(rn, col));
                        if raw == NULL_WORD || raw == absent_span {
                            continue;
                        }
                        let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
                        let end = usize::try_from(raw & u64::from(u32::MAX)).unwrap_or(usize::MAX);
                        if end <= raw_bytes.len() {
                            answer_loc = self.locators.locate(file_id, bytes, Offset::from(start));
                            break;
                        }
                    }
                }
            }
            places.push(answer_loc);
        }
        Ok(places)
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

/// Extracts the path of any [`RequestFile`] variant.
#[must_use = "Use the file path to match inventory entries and report diagnostics."]
pub(crate) fn request_file_path<'r>(file: &'r RequestFile<'r>) -> SourcePath<'r> {
    match file {
        RequestFile::Read { path, .. }
        | RequestFile::OnDisk { path, .. }
        | RequestFile::Absent { path, .. } => *path,
        RequestFile::Unread { refused, .. } => SourcePath::from(refused.path.as_ref()),
    }
}

/// Extracts the [`FileId`] of any [`RequestFile`] variant.
#[must_use = "Use the FileId to address frontiers and file bytes."]
pub(crate) const fn request_file_id(file: &RequestFile<'_>) -> FileId {
    match *file {
        RequestFile::Read { file, .. }
        | RequestFile::OnDisk { file, .. }
        | RequestFile::Unread { file, .. }
        | RequestFile::Absent { file, .. } => file,
    }
}

/// Formats the undeclared-path refusal using the path string itself.
fn undeclared_path_refusal(path: SourcePath<'_>) -> FileRefusal {
    let text = path.as_ref();
    FileRefusal::Project(ProjectRefusal::from(format!(
        "{MSG_UNDECLARED_PATH_PREFIX}{text}"
    )))
}

/// Validates admitted request paths in order against the sorted project inventory, rejecting
/// unknown paths (`undeclared path {p}`) and duplicates (`duplicate admitted path`).
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] on an undeclared or duplicate admitted path.
pub(crate) fn resolve_admitted_paths(
    files: &[RequestFile<'_>],
    inventory: &[FilePath],
    inventory_numbers: &[FileId],
) -> Result<Vec<FileId>, FileRefusal> {
    let mut admitted = Vec::with_capacity(files.len());
    let mut seen = BTreeSet::new();
    for file in files {
        let path = request_file_path(file);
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

/// Sub-service owning the injected catalog and operator catalog for evaluating request readiness,
/// closed plan scope verification, and withheld verdicts.
#[derive(Debug)]
pub(crate) struct ReadinessService<Cat, Op> {
    /// Shared relation catalog metadata.
    catalog: Arc<Cat>,
    /// Shared operator catalog metadata.
    operators: Arc<Op>,
}

impl<Cat, Op> ReadinessService<Cat, Op>
where
    Cat: Catalog,
    Op: OperatorCatalog,
{
    /// Constructs a readiness service owning `catalog` and `operators`.
    pub(crate) const fn new(catalog: Arc<Cat>, operators: Arc<Op>) -> Self {
        Self { catalog, operators }
    }

    /// Returns the query word of an operator call when it is unverified in cross-file scope under
    /// `certainty`, or `None` when verified.
    fn unverified_operator_word(
        &self,
        call: &OperatorCall,
        certainty: InputCertainty,
    ) -> Option<OperatorWord<'static>> {
        let name = self.operators.name(call);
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
        unverified.then(|| self.operators.word(name))
    }

    /// Validates every demanded non-carried operator step in `plan` for cross-file scope safety.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] with `project scope is unverified for {op}` when an operator
    /// is unverified in cross-file scope or when `order`/`subtree-class` runs on an uncertain input.
    pub(crate) fn validate_closed_plan(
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
            for &src in ryo_operators::prepare::service::inputs(plan, node) {
                if !visited.contains(&src) {
                    stack.push((src, false));
                }
            }
        }

        let mut uncertain: FxHashSet<PlanNodeId> =
            incomplete.iter().map(|item| item.input).collect();
        for node in demanded {
            let node_inputs = ryo_operators::prepare::service::inputs(plan, node);
            if node_inputs.iter().any(|src| uncertain.contains(src)) {
                let _ins = uncertain.insert(node);
            }
            if carried_nodes.contains(&node) {
                continue;
            }
            let call = ryo_operators::prepare::service::call(plan, node);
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

    /// Returns the catalog name of `filesystem.file` from the injected catalog.
    fn filesystem_file_name(&self) -> NameRef<'static> {
        self.catalog.name(FilesystemFile::relation())
    }

    /// Appends project-scope partials read by `coverage` into `partial` and `incomplete_names`.
    fn collect_project_partials<S>(
        &self,
        coverage: &RuleCoverage,
        population: Option<&CollectedPopulation<S::Packed>>,
        joined: &JoinedHandovers<S>,
        partial: &mut Vec<CrossFilePartial>,
        incomplete_names: &mut Vec<IncompleteNamed>,
    ) where
        S: Tables,
    {
        let Some(pop) = population else {
            return;
        };
        for item in &pop.partials {
            let rel_name: &str = self.catalog.name(item.relation).into();
            if !coverage.reads.iter().any(|read| read.as_ref() == rel_name) {
                continue;
            }
            partial.push(CrossFilePartial {
                at: item.at.clone(),
                read: PartialRead::catalog(item.relation, item.cause.clone(), item.lacking),
            });
            let scope = match &item.at {
                PartialPlace::Repository => IncompleteScope::Repository,
                PartialPlace::File(path) => joined
                    .path_ids
                    .get(path)
                    .map_or(IncompleteScope::Repository, |&id| IncompleteScope::File(id)),
            };
            incomplete_names.push(IncompleteNamed {
                name: RelationName::from(rel_name.to_owned()),
                scope,
            });
        }
    }

    /// Records per-file cut frontier partials and syntax-rejected files for a cut rule.
    fn collect_frontier_readiness<S>(
        &self,
        binding: BindingPlace,
        request: RequestPlace,
        files: &[RequestFile<'_>],
        joined: &JoinedHandovers<S>,
        partial: &mut Vec<CrossFilePartial>,
        incomplete_names: &mut Vec<IncompleteNamed>,
    ) -> Result<FrontierReadiness, FileRefusal>
    where
        S: Tables,
    {
        let mut skipped: Vec<FilePath> = Vec::new();
        {
            let frontiers_guard = joined
                .frontiers
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for req_file in files {
                let file_id = request_file_id(req_file);
                let key = FrontierSlotKey {
                    file: file_id,
                    binding,
                    request,
                };
                let Some(frontier) = frontiers_guard.get(&key) else {
                    continue;
                };
                match frontier.as_ref() {
                    OwnedCutFrontier::Rows {
                        partial: file_parts,
                        ..
                    }
                    | OwnedCutFrontier::Empty {
                        partial: file_parts,
                    } => {
                        if file_parts.is_empty() {
                            continue;
                        }
                        let path = FilePath::from(request_file_path(req_file).as_ref().to_owned());
                        let scope = joined
                            .path_ids
                            .get(&path)
                            .map_or(IncompleteScope::File(file_id), |&id| {
                                IncompleteScope::File(id)
                            });
                        for part in file_parts {
                            partial.push(CrossFilePartial {
                                at: PartialPlace::File(path.clone()),
                                read: part.clone(),
                            });
                            let rel_name = if let Some(rel) = part.catalog_relation() {
                                RelationName::from(<&str>::from(self.catalog.name(rel)).to_owned())
                            } else if let Some(name) = part.named_relation() {
                                name.clone()
                            } else {
                                continue;
                            };
                            incomplete_names.push(IncompleteNamed {
                                name: rel_name,
                                scope,
                            });
                        }
                    }
                    OwnedCutFrontier::SyntaxRejected => {
                        skipped.push(FilePath::from(
                            request_file_path(req_file).as_ref().to_owned(),
                        ));
                    }
                    OwnedCutFrontier::Refused(refusal) => return Err(refusal.clone()),
                }
            }
        }
        skipped.sort_unstable();
        skipped.dedup();
        let fs_name: &str = self.filesystem_file_name().into();
        let all_skipped = if !files.is_empty()
            && files.iter().all(|req_file| {
                skipped
                    .binary_search_by(|skip_path| {
                        skip_path.as_ref().cmp(request_file_path(req_file).as_ref())
                    })
                    .is_ok()
            }) {
            for path in &skipped {
                partial.push(CrossFilePartial {
                    at: PartialPlace::File(path.clone()),
                    read: PartialRead::named(
                        RelationName::from(fs_name.to_owned()),
                        PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned()),
                        Missing::Any,
                    ),
                });
            }
            AllSkipped::Yes
        } else {
            AllSkipped::No
        };
        Ok(FrontierReadiness {
            skipped,
            all_skipped,
        })
    }

    /// Inspects project partials, per-file frontiers, syntax rejections, and absent files to
    /// determine whether a rule is withheld or ready to evaluate with its [`IncompleteRead`] set.
    ///
    /// # Errors
    ///
    /// Propagates any per-file [`FileRefusal`] carried in a cut frontier.
    pub(crate) fn prepare_request_readiness<S>(
        &self,
        req: &ReadinessRequest<'_, S>,
    ) -> Result<ReadinessVerdict, FileRefusal>
    where
        S: Tables,
    {
        let mut partial = Vec::new();
        let mut incomplete_names: Vec<IncompleteNamed> = Vec::new();
        self.collect_project_partials(
            req.coverage,
            req.population,
            req.joined,
            &mut partial,
            &mut incomplete_names,
        );

        let fs_name: &str = self.filesystem_file_name().into();
        if req.files.is_empty()
            && !req.inventory.is_empty()
            && req.cut_presence == CutPresence::Split
        {
            let mut withheld_partials = Vec::with_capacity(req.inventory.len() + partial.len());
            for inv_path in req.inventory {
                withheld_partials.push(CrossFilePartial {
                    at: PartialPlace::File(inv_path.clone()),
                    read: PartialRead::named(
                        RelationName::from(fs_name.to_owned()),
                        PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned()),
                        Missing::Any,
                    ),
                });
            }
            withheld_partials.extend(partial);
            return Ok(ReadinessVerdict::Withheld {
                partial: withheld_partials,
                skipped: Vec::new(),
            });
        }

        let skipped = if req.cut_presence == CutPresence::Split {
            let frontier_state = self.collect_frontier_readiness(
                req.binding,
                req.request,
                req.files,
                req.joined,
                &mut partial,
                &mut incomplete_names,
            )?;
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

        let reads_fs_file = req
            .coverage
            .reads
            .iter()
            .any(|read| read.as_ref() == fs_name);
        if req.cut_presence == CutPresence::Uncut && reads_fs_file {
            for req_file in req.files {
                if let RequestFile::Absent { path, .. } = req_file {
                    let already_reported = partial.iter().any(|entry| match &entry.at {
                        PartialPlace::File(existing) => existing.as_ref() == path.as_ref(),
                        PartialPlace::Repository => false,
                    });
                    if !already_reported {
                        partial.push(CrossFilePartial {
                            at: PartialPlace::File(FilePath::from(path.as_ref().to_owned())),
                            read: PartialRead::named(
                                RelationName::from(fs_name.to_owned()),
                                PartialCause::from(MSG_ABSENT_FILE.to_owned()),
                                Missing::Any,
                            ),
                        });
                    }
                }
            }
        }

        let bases = ryo_programs::bases(req.programs, req.rule);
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
