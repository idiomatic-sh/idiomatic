//! Resource-level declared-relation checks and single-workflow dynamic-disk query dispatch
//! (`SdkQueryUseCaseImpl`).

use super::cache::interface::CacheEntryServicePort;
use super::cache::types::CacheBacking;
use super::report::interface::ReportEntryServicePort;
use super::report::types::{RoundTally, TallyDelivery};
use super::run::connections;
use super::run::constants::{EMPTY_ROOT_MESSAGE, MISSING_ANSWER_MESSAGE};
use super::run::errors::RegistrationError;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::types::FileRelation;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, FailedPort, ProjectRepository, QueryBatchReport, QueryBuildIdentity,
    QueryCacheKeepOutcome, QueryCacheSnapshot, QueryCorpus, QueryDiagnostic, QueryKeptScope,
    QueryNumber, QueryReport, QueryRoundTally, RunReport, RunRequest, SessionReportOutput,
};
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// Extracts the column schema of a [`FileRelation`] for conflict comparison.
fn relation_columns(relation: &FileRelation) -> Vec<ShapeColumn> {
    relation
        .columns
        .iter()
        .map(|col| ShapeColumn {
            name: ColumnName::from(String::from(<&str>::from(col.name))),
            kind: col.kind,
        })
        .collect()
}

/// Resolves the next zero-based ordinal before appending a language connection.
pub(crate) fn registration_number(count: Count) -> Result<LanguageNumber, RegistrationError> {
    u32::try_from(usize::from(count))
        .map(LanguageNumber::from)
        .map_err(|_overflow| RegistrationError::CapacityExceeded)
}

/// Language identity paired with its declared named file relations for compatibility checks.
pub(crate) struct DeclaredLanguage<'a> {
    /// Registered language name.
    pub(crate) name: &'a LanguageName,
    /// Declared named file relations.
    pub(crate) relations: &'a [FileRelation],
}

/// Validates uniqueness, self-consistency, and cross-language named-relation schema compatibility
/// for an incoming language declaration against already-registered languages.
pub(crate) fn check_declared_compatible(
    existing: &[DeclaredLanguage<'_>],
    incoming: &DeclaredLanguage<'_>,
) -> Result<LanguageNumber, RegistrationError> {
    if existing.iter().any(|entry| entry.name == incoming.name) {
        return Err(RegistrationError::DuplicateLanguage {
            name: incoming.name.clone(),
        });
    }
    let mut incoming_seen: Vec<(RelationName, Vec<ShapeColumn>)> = Vec::new();
    for incoming_rel in incoming.relations {
        let incoming_name = RelationName::from(String::from(<&str>::from(incoming_rel.name)));
        let incoming_cols = relation_columns(incoming_rel);
        if let Some((_, prior_cols)) = incoming_seen
            .iter()
            .find(|(name, _)| *name == incoming_name)
        {
            if *prior_cols != incoming_cols {
                return Err(RegistrationError::ConflictingNamedRelation {
                    relation: incoming_name,
                    existing_language: incoming.name.clone(),
                    conflicting_language: incoming.name.clone(),
                });
            }
        } else {
            incoming_seen.push((incoming_name.clone(), incoming_cols.clone()));
        }
        for entry in existing {
            for existing_rel in entry.relations {
                let existing_name =
                    RelationName::from(String::from(<&str>::from(existing_rel.name)));
                if existing_name == incoming_name && relation_columns(existing_rel) != incoming_cols
                {
                    return Err(RegistrationError::ConflictingNamedRelation {
                        relation: incoming_name,
                        existing_language: entry.name.clone(),
                        conflicting_language: incoming.name.clone(),
                    });
                }
            }
        }
    }
    registration_number(Count::from(existing.len()))
}

/// Merges named relation declarations across registered languages into deduplicated
/// [`NamedRelationSchema`] entries, rejecting conflicting column schemas.
pub(crate) fn collect_declared_relations(
    declared: &[DeclaredLanguage<'_>],
) -> Result<Vec<NamedRelationSchema>, QueryDiagnostic> {
    let mut seen: Vec<NamedRelationSchema> = Vec::new();
    for entry in declared {
        for relation in entry.relations {
            let name = RelationName::from(String::from(<&str>::from(relation.name)));
            let columns = relation_columns(relation);
            if let Some(existing) = seen.iter().find(|schema| schema.name == name) {
                if existing.columns != columns {
                    return Err(QueryDiagnostic::from(format!(
                        "conflicting named relation `{}` declared with incompatible schemas",
                        name.as_ref()
                    )));
                }
            } else {
                seen.push(NamedRelationSchema { name, columns });
            }
        }
    }
    Ok(seen)
}

/// Target lane for one request slot inside [`SdkQueryUseCaseImpl`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DispatchLane {
    /// Zero-disk-I/O in-memory `Corpus::Given` workflow.
    Given,
    /// Empty disk root rejected before reaching disk or listed-file resolution.
    EmptyDiskRoot,
    /// Shared `CorpusSelection::DynamicDisk` workflow (no cache-directory skip needed).
    DefaultDisk,
    /// Dynamic-disk workflow excluding the exact root-relative cache directory path.
    SkippedDisk(FilePath),
}

/// One request paired with its original batch position.
struct IndexedSlot {
    /// Original index in the caller's batch.
    index: Count,
    /// Caller request.
    request: BatchQueryRequest,
}

/// Reflects build-identity refusal overrides inside `round_tally` before report delivery.
fn record_unidentified_refusal(
    round_tally: &mut QueryRoundTally,
    reason: &QueryDiagnostic,
    newly_failed: QueryNumber,
) {
    if newly_failed.0 <= 0_i64 {
        return;
    }
    if round_tally.failed_calls.0 == 0_i64 {
        round_tally.failed_calls = QueryNumber(1_i64);
    }
    round_tally.refused = QueryNumber(round_tally.refused.0.saturating_add(newly_failed.0));
    let prev = round_tally.reasons.get(reason).copied().unwrap_or_default();
    let _old = round_tally.reasons.insert(
        reason.clone(),
        QueryNumber(prev.0.saturating_add(newly_failed.0)),
    );
}

/// Adds `rhs` into `lhs` for typed per-round tally aggregation across split dispatch lanes.
fn merge_tally(lhs: &mut QueryRoundTally, rhs: &QueryRoundTally) {
    let add = |left: QueryNumber, right: QueryNumber| QueryNumber(left.0.saturating_add(right.0));
    lhs.calls = add(lhs.calls, rhs.calls);
    lhs.requests = add(lhs.requests, rhs.requests);
    lhs.failed_calls = add(lhs.failed_calls, rhs.failed_calls);
    lhs.programs = add(lhs.programs, rhs.programs);
    lhs.bindings = add(lhs.bindings, rhs.bindings);
    lhs.sources = add(lhs.sources, rhs.sources);
    lhs.reads = add(lhs.reads, rhs.reads);
    lhs.parses = add(lhs.parses, rhs.parses);
    lhs.skipped = add(lhs.skipped, rhs.skipped);
    lhs.evaluated = add(lhs.evaluated, rhs.evaluated);
    lhs.productive = add(lhs.productive, rhs.productive);
    lhs.refused_files = add(lhs.refused_files, rhs.refused_files);
    lhs.refused = add(lhs.refused, rhs.refused);
    lhs.literal_positions = add(lhs.literal_positions, rhs.literal_positions);
    lhs.distinct_pairs = add(lhs.distinct_pairs, rhs.distinct_pairs);
    lhs.certified = add(lhs.certified, rhs.certified);
    lhs.bound_proofs = add(lhs.bound_proofs, rhs.bound_proofs);
    lhs.empty = add(lhs.empty, rhs.empty);
    lhs.requirement_programs = add(lhs.requirement_programs, rhs.requirement_programs);
    lhs.requirement_bindings = add(lhs.requirement_bindings, rhs.requirement_bindings);
    lhs.visit_projects = add(lhs.visit_projects, rhs.visit_projects);
    lhs.reused_binding_entries = add(lhs.reused_binding_entries, rhs.reused_binding_entries);
    lhs.bulk_screen_files = add(lhs.bulk_screen_files, rhs.bulk_screen_files);
    lhs.step_runs = add(lhs.step_runs, rhs.step_runs);
    lhs.nodes_made = add(lhs.nodes_made, rhs.nodes_made);
    for (reason, count) in &rhs.reasons {
        let prev = lhs.reasons.get(reason).copied().unwrap_or_default();
        let _old = lhs.reasons.insert(reason.clone(), add(prev, *count));
    }
}

/// Single-workflow dynamic-disk dispatcher for `Linter`, preserving zero-disk-I/O `Corpus::Given`
/// isolation, strict root canonicalization, `CacheAdapter::at()` directory skips, REQ-SDK-9
/// build-identity enforcement, and typed per-round session reporting.
pub(crate) struct SdkQueryUseCaseImpl<U, G, C, B, R> {
    /// Shared `CorpusSelection::DynamicDisk` workflow serving arbitrary disk roots with one pool,
    /// one cache, one budget, and one session reporter.
    default_disk: U,
    /// Dedicated `CorpusSelection::Memory` workflow (`MissingProbeMode::GivenOnly`) for zero-disk
    /// `Corpus::Given` requests.
    given: G,
    /// Cache entry used solely for root-relative skip computation on file-backed stores.
    cache: C,
    /// Builder creating a skip-scoped `DynamicDisk` workflow only when a file cache lies beneath a
    /// scanned root.
    build_skipped: B,
    /// Cached skip-scoped workflows keyed by root-relative skip path (typically empty or 1 entry).
    skipped: Mutex<BTreeMap<FilePath, Arc<U>>>,
    /// Pre-recorded build identification failure enforcing REQ-SDK-9 when present.
    unidentified_reason: Option<QueryDiagnostic>,
    /// Caller's session report entry.
    report: R,
}

impl<U, G, C, B, R> Debug for SdkQueryUseCaseImpl<U, G, C, B, R> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(SdkQueryUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<U, G, C, B, R> SdkQueryUseCaseImpl<U, G, C, B, R>
where
    U: QueryUseCase,
    G: QueryUseCase,
    C: CacheEntryServicePort,
    B: Fn(FilePath) -> U + Send + Sync,
    R: ReportEntryServicePort,
{
    /// Builds an [`SdkQueryUseCaseImpl`] over its shared dynamic-disk workflow, given-only
    /// workflow, cache skip metadata, skip-scoped builder, build-ID policy, and report entry.
    #[must_use = "wrap SdkQueryUseCaseImpl in LintEntryService before placing inside Linter"]
    pub(crate) fn new(
        default_disk: U,
        given: G,
        cache: C,
        build_skipped: B,
        unidentified_reason: Option<QueryDiagnostic>,
        report: R,
    ) -> Self {
        Self {
            default_disk,
            given,
            cache,
            build_skipped,
            skipped: Mutex::new(BTreeMap::new()),
            unidentified_reason,
            report,
        }
    }

    /// Returns the skip-scoped workflow excluding `skip_path` without holding any lock during
    /// query execution.
    fn workflow_for_skip(&self, skip_path: &FilePath) -> Arc<U> {
        {
            let guard = self.skipped.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = guard.get(skip_path) {
                return Arc::clone(existing);
            }
        }
        let created = Arc::new((self.build_skipped)(skip_path.clone()));
        let mut guard = self.skipped.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.get(skip_path) {
            return Arc::clone(existing);
        }
        let _prev = guard.insert(skip_path.clone(), Arc::clone(&created));
        created
    }

    /// Strictly canonicalizes existing disk roots on `request` (without lexically collapsing `..`)
    /// and determines which dispatch lane owns `request`.
    fn prepare_slot(&self, request: &mut BatchQueryRequest) -> DispatchLane {
        if matches!(request.corpus, QueryCorpus::Given(_)) {
            return DispatchLane::Given;
        }
        if request.root.as_os_str().is_empty() {
            return DispatchLane::EmptyDiskRoot;
        }
        let canonical_root = connections::canonical_root_key(&request.root);
        if let Some(canon) = &canonical_root {
            request.root = PathBuf::from(canon.as_ref());
        }
        if let ProjectRepository::Disk(repo_root) = &mut request.project.authority.repository
            && let Some(canon_repo) = connections::canonical_root_key(repo_root)
        {
            *repo_root = PathBuf::from(canon_repo.as_ref());
        }
        if self.cache.backing() == CacheBacking::FileBacked
            && let Some(root_path) = canonical_root
        {
            let skipped = self.cache.skipped(&root_path);
            if let Some(first) = skipped.0.into_iter().next() {
                return DispatchLane::SkippedDisk(first);
            }
        }
        DispatchLane::DefaultDisk
    }

    /// Dispatches one homogeneous lane and returns its typed [`QueryBatchReport`].
    fn dispatch_lane(
        &self,
        lane: &DispatchLane,
        batch: Vec<BatchQueryRequest>,
    ) -> QueryBatchReport<QueryError> {
        match lane {
            DispatchLane::Given => self.given.query_batch_with_tally(batch),
            DispatchLane::EmptyDiskRoot => {
                let count = batch.len();
                let count_num = QueryNumber(i64::try_from(count).unwrap_or(i64::MAX));
                let mut reasons = BTreeMap::new();
                let _old = reasons.insert(QueryDiagnostic::from(EMPTY_ROOT_MESSAGE), count_num);
                QueryBatchReport {
                    results: std::iter::repeat_with(|| {
                        Err(QueryError::Io {
                            what: FailedPort::Corpus,
                            reason: String::from(EMPTY_ROOT_MESSAGE),
                        })
                    })
                    .take(count)
                    .collect(),
                    round_tally: QueryRoundTally {
                        calls: QueryNumber(1_i64),
                        requests: count_num,
                        failed_calls: QueryNumber(1_i64),
                        refused: count_num,
                        reasons,
                        ..QueryRoundTally::default()
                    },
                }
            }
            DispatchLane::DefaultDisk => self.default_disk.query_batch_with_tally(batch),
            DispatchLane::SkippedDisk(skip_path) => {
                let entry = self.workflow_for_skip(skip_path);
                entry.query_batch_with_tally(batch)
            }
        }
    }
}

impl<U, G, C, B, R> QueryUseCase for SdkQueryUseCaseImpl<U, G, C, B, R>
where
    U: QueryUseCase,
    G: QueryUseCase,
    C: CacheEntryServicePort,
    B: Fn(FilePath) -> U + Send + Sync,
    R: ReportEntryServicePort,
{
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        self.query_batch_with_tally(vec![request])
            .results
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                Err(QueryError::Execution {
                    reason: String::from(MISSING_ANSWER_MESSAGE),
                })
            })
    }

    fn query_batch(
        &self,
        requests: Vec<BatchQueryRequest>,
    ) -> Vec<Result<QueryReport, QueryError>> {
        self.query_batch_with_tally(requests).results
    }

    fn query_batch_with_tally(
        &self,
        mut requests: Vec<BatchQueryRequest>,
    ) -> QueryBatchReport<QueryError> {
        if requests.is_empty() {
            return QueryBatchReport {
                results: Vec::new(),
                round_tally: QueryRoundTally::default(),
            };
        }
        let mut lanes: Vec<DispatchLane> = Vec::with_capacity(requests.len());
        for request in &mut requests {
            lanes.push(self.prepare_slot(request));
        }

        let uniform_lane = lanes
            .first()
            .filter(|first| lanes.iter().all(|lane| lane == *first))
            .cloned();

        let (raw_answers, mut round_tally) = if let Some(lane) = uniform_lane {
            let batch_report = self.dispatch_lane(&lane, requests);
            (batch_report.results, batch_report.round_tally)
        } else {
            let total = requests.len();
            let mut grouped: BTreeMap<DispatchLane, Vec<IndexedSlot>> = BTreeMap::new();
            for (idx, (lane, request)) in lanes.into_iter().zip(requests).enumerate() {
                grouped.entry(lane).or_default().push(IndexedSlot {
                    index: Count::from(idx),
                    request,
                });
            }
            let mut scattered: Vec<Option<Result<QueryReport, QueryError>>> =
                std::iter::repeat_with(|| None).take(total).collect();
            let mut merged_tally = QueryRoundTally::default();
            for (lane, slots) in grouped {
                let (indices, batch): (Vec<Count>, Vec<BatchQueryRequest>) = slots
                    .into_iter()
                    .map(|slot| (slot.index, slot.request))
                    .unzip();
                let batch_report = self.dispatch_lane(&lane, batch);
                merge_tally(&mut merged_tally, &batch_report.round_tally);
                for (idx, answer) in indices.iter().zip(batch_report.results) {
                    if let Some(cell) = scattered.get_mut(usize::from(*idx)) {
                        *cell = Some(answer);
                    }
                }
            }
            let answers = scattered
                .into_iter()
                .map(|slot| {
                    slot.unwrap_or_else(|| {
                        Err(QueryError::Execution {
                            reason: String::from(MISSING_ANSWER_MESSAGE),
                        })
                    })
                })
                .collect();
            (answers, merged_tally)
        };

        let results = if let Some(reason) = self.unidentified_reason.as_ref() {
            let mut newly_failed = 0_i64;
            let overridden: Vec<Result<QueryReport, QueryError>> = raw_answers
                .into_iter()
                .map(|answer| match answer {
                    Err(
                        err @ (QueryError::PathNotText { .. }
                        | QueryError::Io {
                            what: FailedPort::Corpus,
                            ..
                        }),
                    ) => Err(err),
                    Ok(_) => {
                        newly_failed = newly_failed.saturating_add(1_i64);
                        Err(QueryError::Execution {
                            reason: reason.0.clone(),
                        })
                    }
                    Err(_) => Err(QueryError::Execution {
                        reason: reason.0.clone(),
                    }),
                })
                .collect();
            record_unidentified_refusal(&mut round_tally, reason, QueryNumber(newly_failed));
            overridden
        } else {
            raw_answers
        };

        if self.report.tally_delivery() == TallyDelivery::Deliver {
            let tally = RoundTally::from(&round_tally);
            let _delivery = self.report.report(&tally);
        }

        QueryBatchReport {
            results,
            round_tally,
        }
    }

    fn rows(&self, mut request: RunRequest) -> Result<RunReport, QueryError> {
        if request.root.as_os_str().is_empty() {
            return Err(QueryError::Io {
                what: FailedPort::Corpus,
                reason: String::from(EMPTY_ROOT_MESSAGE),
            });
        }
        if let Some(canonical) = connections::canonical_root_key(&request.root) {
            request.root = PathBuf::from(canonical.as_ref());
        }
        self.default_disk.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        self.default_disk.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        self.default_disk.session_report()
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        self.default_disk.cache_read()
    }

    fn cache_keep(&self, scopes: Vec<QueryKeptScope>) -> Result<QueryCacheKeepOutcome, QueryError> {
        self.default_disk.cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        self.default_disk.cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        self.default_disk.verify_scheduler()
    }
}
