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
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::joined::types::{FrontierSlotKey, ShardPaths};
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::concepts::last_reader::types::RetainedSlot;
use crate::cross_file::constants::{
    LOCATE_DISK_BYTE_BUDGET, MSG_DUPLICATE_ADMITTED_PATH, MSG_UNVERIFIED_SCOPE_PREFIX,
    MSG_WITHHELD_SKIPPED, NULL_WORD,
};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{
    CollectedPartial, CrossFilePartial, CrossFilePoint, OwnedCutFrontier, PartialPlace, RequestFile,
};
use crate::scan::types::{PartialRead, PartialTarget};
use crate::source_read::interface::SourceReadServicePort;
use crate::source_read::types::ProjectSource;
use std::collections::hash_map::Entry;

use super::types::AdmittedFileIds;
use super::types::CandidatePlaces;
use crate::cross_file::concepts::framing::types::CarriedNodeSet;
use crate::cross_file::concepts::framing::types::FileSourceMap;
use crate::scan::errors::{FileRefusal, PartialCause, ProjectRefusal};
use crate::scan::types::FileBytes;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::{ByteSlice, FilePath, SourcePath};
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
use ryo_relations::description::types::RelationName;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::{
    schema::Shape,
    types::{ByteSpan, CellWord, Count, Offset, RowNumber},
};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::{
    interface::LocateServicePort as Locate,
    types::{Line, LineColumn},
};
use std::collections::{BTreeSet, VecDeque};
use std::ops::Deref;

mod locate;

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

impl<'a, P, S, Src, L, K> CandidateWriter<'a, P, S, Src, L, K> {
    /// Binds readiness owner, store, source observer, and per-file locator cache.
    pub(super) fn with(
        owner: &'a P,
        store: &'a S,
        observe: &'a Src,
        cache: &'a mut LocateCache<L, K>,
    ) -> Self {
        Self {
            owner,
            store,
            observe,
            cache,
        }
    }
}

impl<'a, P, R> ReadinessCheckReader<'a, P, R> {
    /// Binds readiness owner and retained cut handover store.
    pub(super) const fn with(owner: &'a P, retention: &'a R) -> Self {
        Self { owner, retention }
    }
}

impl<'a, O, S, Src, L, K> From<(&'a O, (&'a S, &'a Src), &'a mut LocateCache<L, K>)>
    for CandidateWriter<'a, O, S, Src, L, K>
{
    fn from(
        (owner, (store, observe), cache): (&'a O, (&'a S, &'a Src), &'a mut LocateCache<L, K>),
    ) -> Self {
        Self::with(owner, store, observe, cache)
    }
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
        file_sources: &FileSourceMap<'_>,
    ) -> Result<CandidatePlaces, FileRefusal> {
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
            let span_cols = locate::collect_span_columns(columns, emit);

            let mut places = Vec::with_capacity(row_count);
            for row_idx in 0_usize..row_count {
                let rn = RowNumber::from(
                    Count::from(row_idx)
                        .checked_fit::<u32>()
                        .ok_or(FileRefusal::OverBudget)?,
                );
                for &col in &span_cols {
                    locate::validate_span_cell(reader.cell(rn, col), absent_span)?;
                }
                let subj_file = locate::subject_file_of(subj_kind, reader.cell(rn, emit.subject));

                let mut answer_loc = AnswerPlace {
                    line: Line::from(0_u32),
                    column: LineColumn::from(0_u32),
                };
                if let Some(file_id) = subj_file
                    && let Some(&source) = file_sources.0.get(&file_id)
                {
                    if let FileSource::OnDisk(path) = source
                        && let Entry::Vacant(slot) = cache.on_disk_bytes.entry(file_id)
                    {
                        match observe.read_bytes(path) {
                            ProjectSource::Bytes(bytes) => {
                                locate::cache_disk_bytes(cache, file_id, bytes);
                            }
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
                            let start = u32::from(CellWord::from(raw).high());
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
            Ok(CandidatePlaces(places))
        })();
        let rows_len = located.as_ref().map_or(0_usize, |places| places.0.len());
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
            OperatorName::Order | OperatorName::OrderedMatch | OperatorName::SubtreeClass => {
                certainty == InputCertainty::Uncertain
            }
            OperatorName::FitsRendered
            | OperatorName::Follow
            | OperatorName::GroupOrdinal
            | OperatorName::OrderedDfs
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
        shard_paths: &mut ShardPaths<'_>,
        partial: &mut Vec<CrossFilePartial>,
        incomplete_names: &mut Vec<IncompleteNamed>,
    ) -> Result<(), FileRefusal> {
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
                PartialPlace::File(path) => {
                    IncompleteScope::File(CheckedFileId::try_from((&mut *shard_paths, path))?.0)
                }
            };
            incomplete_names.push(IncompleteNamed {
                name: RelationName::from(rel_name.to_owned()),
                scope,
            });
        }
        Ok(())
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
        Self::with(owner, retention)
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
    ) -> Result<AdmittedFileIds, FileRefusal> {
        let mut admitted = Vec::with_capacity(files.len());
        let mut seen = BTreeSet::new();
        for file in files {
            let path = SourcePath::from(file);
            let Ok(slot) = inventory.binary_search_by(|inv| inv.as_ref().cmp(path.as_ref())) else {
                return Err(locate::undeclared_path_refusal(path));
            };
            let Some(&num) = inventory_numbers.get(slot) else {
                return Err(locate::undeclared_path_refusal(path));
            };
            if !seen.insert(num) {
                return Err(FileRefusal::Project(ProjectRefusal::from(
                    MSG_DUPLICATE_ADMITTED_PATH.to_owned(),
                )));
            }
            admitted.push(num);
        }
        Ok(AdmittedFileIds(admitted))
    }

    fn validate_closed_plan(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        carried_nodes: &CarriedNodeSet,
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
            if carried_nodes.0.contains(&node) {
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
            if carried_nodes.0.contains(&node) {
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
        shard_paths: &mut ShardPaths<'_>,
    ) -> Result<ReadinessVerdict, FileRefusal> {
        let mut partial = Vec::new();
        let mut incomplete_names: Vec<IncompleteNamed> = Vec::new();
        if let Some(pop) = req.population {
            self.owner.collect_project_partials(
                req.coverage,
                &pop.partials,
                shard_paths,
                &mut partial,
                &mut incomplete_names,
            )?;
        }

        let fs_name: &str = self.owner.filesystem_file_name().into();
        let fs_relation = RelationName::from(fs_name.to_owned());
        if req.files.is_empty()
            && !req.inventory.is_empty()
            && req.cut_presence == CutPresence::Split
        {
            return Ok(locate::build_withheld_inventory_verdict(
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
            locate::append_absent_uncut_partials(&fs_relation, req.files, &mut partial);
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
            partial.push(locate::named_file_partial(
                path.clone(),
                fs_relation,
                &cause,
            ));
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

impl<L, I> Debug for LocateCache<L, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LocateCache))
            .field(stringify!(on_disk_bytes_total), &self.on_disk_bytes_total)
            .finish_non_exhaustive()
    }
}
