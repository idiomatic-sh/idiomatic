//! Resource-level declared-relation checks and single-workflow dynamic-disk query dispatch
//! (`SdkQueryUseCaseImpl`).

use super::cache::errors::CacheError;
use super::cache::interface::CacheEntryServicePort;
use super::cache::types::CacheBacking;
use super::report::interface::ReportEntryServicePort;
use super::report::types::{RoundTally, TallyDelivery};
use super::run::connections;
use super::run::constants::MISSING_ANSWER_MESSAGE;
use super::run::errors::RegistrationError;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::types::FileRelation;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, FailedPort, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryCorpus, QueryDiagnostic, QueryNumber, QueryReport, QueryRoundTally,
    RunReport, RunRequest, SessionReportOutput,
};
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use std::collections::BTreeMap;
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
    /// Invalid disk root rejected before reaching disk or listed-file resolution.
    RefusedDisk(QueryDiagnostic),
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

/// Cached build-identity resolution state evaluated lazily on the first disk dispatch.
#[derive(Clone, Debug)]
enum BuildIdentityState {
    /// Store build identity resolved cleanly (or store is non-file-backed).
    Verified,
    /// Store build identity could not be resolved; disk runs must fail with this diagnostic.
    Unidentified(QueryDiagnostic),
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
/// isolation, strict root canonicalization, `CacheAdapter::at()` directory skips, lazy REQ-SDK-9
/// build-identity enforcement on disk runs only, and typed per-round session reporting.
pub(crate) struct SdkQueryUseCaseImpl<Workflows, Entries> {
    /// Workflows.
    workflows: Workflows,
    /// Lazily verified build-identity state; never probed on `Corpus::Given`-only sessions.
    build_identity: Mutex<Option<BuildIdentityState>>,
    /// Entries.
    entries: Entries,
}
/// Base workflows.
pub(crate) struct BaseWorkflows<D, G> {
    /// Lazily initialized `CorpusSelection::DynamicDisk` workflow serving arbitrary disk roots with
    /// one pool, one cache, one budget, and one session reporter.
    default_disk: D,
    /// Dedicated `CorpusSelection::Memory` workflow (`MissingProbeMode::GivenOnly`) for zero-disk
    /// `Corpus::Given` requests.
    given: G,
}
/// Scoped workflows.
pub(crate) struct ScopedWorkflows<B, S> {
    /// Builder creating a skip-scoped `DynamicDisk` workflow only when a file cache lies beneath a
    /// scanned root.
    build_skipped: B,
    /// Cached skip-scoped workflows keyed by root-relative skip path (typically empty or 1 entry).
    skipped: Mutex<BTreeMap<FilePath, Arc<S>>>,
}
/// Workflows.
pub(crate) struct Workflows<BaseWorkflows, ScopedWorkflows> {
    /// Base workflows.
    base: BaseWorkflows,
    /// Scoped workflows.
    scoped: ScopedWorkflows,
}
/// Entries.
pub(crate) struct Entries<C, R> {
    /// Cache entry used for root-relative skip computation and lazy disk build-ID verification.
    cache: C,
    /// Caller's session report entry.
    report: R,
}

impl<D, G, C, B, S, R> Debug
    for SdkQueryUseCaseImpl<Workflows<BaseWorkflows<D, G>, ScopedWorkflows<B, S>>, Entries<C, R>>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(SdkQueryUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<D, G, C, B, S, R>
    SdkQueryUseCaseImpl<Workflows<BaseWorkflows<D, G>, ScopedWorkflows<B, S>>, Entries<C, R>>
where
    D: QueryUseCase,
    G: QueryUseCase,
    C: CacheEntryServicePort,
    S: QueryUseCase,
    B: Fn(FilePath) -> S + Send + Sync,
    R: ReportEntryServicePort,
{
    /// Builds an [`SdkQueryUseCaseImpl`] over its lazy dynamic-disk workflow, given-only
    /// workflow, cache skip metadata, skip-scoped builder, and report entry.
    #[must_use = "wrap SdkQueryUseCaseImpl in LintEntryService before placing inside Linter"]
    pub(crate) fn new(default_disk: D, given: G, cache: C, build_skipped: B, report: R) -> Self {
        Self {
            workflows: Workflows {
                base: BaseWorkflows {
                    default_disk,
                    given,
                },
                scoped: ScopedWorkflows {
                    build_skipped,
                    skipped: Mutex::new(BTreeMap::new()),
                },
            },
            build_identity: Mutex::new(None),
            entries: Entries { cache, report },
        }
    }

    /// Lazily probes `self.entries.cache.check_build_identity()` strictly once on the first disk batch
    /// (serialized under the mutex, releasing the lock before returning), returning the refusal
    /// diagnostic when the store's build identity is unavailable.
    fn disk_build_identity_failure(&self) -> Option<QueryDiagnostic> {
        let mut guard = self
            .build_identity
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let state = guard.get_or_insert_with(|| match self.entries.cache.check_build_identity() {
            Ok(()) => BuildIdentityState::Verified,
            Err(CacheError::Unidentified { reason } | CacheError::Io { reason }) => {
                BuildIdentityState::Unidentified(reason)
            }
        });
        match state {
            BuildIdentityState::Verified => None,
            BuildIdentityState::Unidentified(reason) => Some(reason.clone()),
        }
    }

    /// Returns the skip-scoped workflow excluding `skip_path` without holding any lock during
    /// query execution.
    fn workflow_for_skip(&self, skip_path: &FilePath) -> Arc<S> {
        {
            let guard = self
                .workflows
                .scoped
                .skipped
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = guard.get(skip_path) {
                return Arc::clone(existing);
            }
        }
        let created = Arc::new((self.workflows.scoped.build_skipped)(skip_path.clone()));
        let mut guard = self
            .workflows
            .scoped
            .skipped
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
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
        let canonical_root = match connections::prepare_request(request) {
            Ok(root) => root,
            Err(reason) => return DispatchLane::RefusedDisk(reason),
        };
        if self.entries.cache.backing() == CacheBacking::FileBacked
            && let Some(root_path) = canonical_root
        {
            let skipped = self.entries.cache.skipped(&root_path);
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
            DispatchLane::Given => self
                .workflows
                .base
                .given
                .query_batch_with_tally(BatchQueryRequests(batch)),
            DispatchLane::RefusedDisk(reason) => {
                let count = batch.len();
                let input_rules = batch
                    .iter()
                    .fold(0_usize, |acc, req| acc.saturating_add(req.rules.len()));
                let count_num = QueryNumber(i64::try_from(count).unwrap_or(i64::MAX));
                let rules_num = QueryNumber(i64::try_from(input_rules).unwrap_or(i64::MAX));
                let mut reasons = BTreeMap::new();
                let _old = reasons.insert(reason.clone(), count_num);
                QueryBatchReport {
                    results: vec![Err(connections::corpus_error(reason.clone())); count],
                    round_tally: QueryRoundTally {
                        calls: count_num,
                        requests: rules_num,
                        failed_calls: count_num,
                        refused: count_num,
                        reasons,
                        ..QueryRoundTally::default()
                    },
                }
            }
            DispatchLane::DefaultDisk => self
                .workflows
                .base
                .default_disk
                .query_batch_with_tally(BatchQueryRequests(batch)),
            DispatchLane::SkippedDisk(skip_path) => {
                let entry = self.workflow_for_skip(skip_path);
                entry.query_batch_with_tally(BatchQueryRequests(batch))
            }
        }
    }
    /// Dispatches a heterogeneous batch grouped by lane, preserving original slot order and
    /// aggregating typed per-round tallies across lanes.
    fn dispatch_mixed_lanes(
        &self,
        lanes: &[DispatchLane],
        requests: Vec<BatchQueryRequest>,
    ) -> QueryBatchReport<QueryError> {
        let total = requests.len();
        let mut grouped: BTreeMap<DispatchLane, Vec<IndexedSlot>> = BTreeMap::new();
        for (idx, (lane, request)) in lanes.iter().cloned().zip(requests).enumerate() {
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
        let results = scattered
            .into_iter()
            .map(|slot| {
                slot.unwrap_or_else(|| {
                    Err(QueryError::Execution {
                        reason: String::from(MISSING_ANSWER_MESSAGE),
                    })
                })
            })
            .collect();
        QueryBatchReport {
            results,
            round_tally: merged_tally,
        }
    }
}

impl<D, G, C, B, S, R> QueryUseCase
    for SdkQueryUseCaseImpl<Workflows<BaseWorkflows<D, G>, ScopedWorkflows<B, S>>, Entries<C, R>>
where
    D: QueryUseCase,
    G: QueryUseCase,
    C: CacheEntryServicePort,
    S: QueryUseCase,
    B: Fn(FilePath) -> S + Send + Sync,
    R: ReportEntryServicePort,
{
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        self.query_batch_with_tally(BatchQueryRequests(vec![request]))
            .results
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                Err(QueryError::Execution {
                    reason: String::from(MISSING_ANSWER_MESSAGE),
                })
            })
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        BatchQueryOutcomes(self.query_batch_with_tally(requests).results)
    }

    fn query_batch_with_tally(&self, requests: BatchQueryRequests) -> QueryBatchReport<QueryError> {
        let mut requests = requests.0;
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

        let has_disk_slot = lanes.iter().any(|lane| {
            matches!(
                lane,
                DispatchLane::DefaultDisk | DispatchLane::SkippedDisk(_)
            )
        });
        let uniform_lane = lanes
            .first()
            .filter(|first| lanes.iter().all(|lane| lane == *first))
            .cloned();

        let batch_report = if let Some(lane) = uniform_lane {
            self.dispatch_lane(&lane, requests)
        } else {
            self.dispatch_mixed_lanes(&lanes, requests)
        };
        let (raw_answers, mut round_tally) = (batch_report.results, batch_report.round_tally);

        let results = if has_disk_slot && let Some(reason) = self.disk_build_identity_failure() {
            apply_identity_failure(lanes, raw_answers, &reason, &mut round_tally)
        } else {
            raw_answers
        };

        if self.entries.report.tally_delivery() == TallyDelivery::Deliver {
            let tally = RoundTally::from(&round_tally);
            let _delivery = self.entries.report.report(&tally);
        }

        QueryBatchReport {
            results,
            round_tally,
        }
    }

    fn rows(&self, mut request: RunRequest) -> Result<RunReport, QueryError> {
        let _key =
            connections::prepare_root(&mut request.root).map_err(connections::corpus_error)?;
        self.workflows.base.default_disk.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        self.workflows.base.default_disk.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        self.workflows.base.default_disk.session_report()
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        self.workflows.base.default_disk.cache_read()
    }

    fn cache_keep(&self, scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, QueryError> {
        self.workflows.base.default_disk.cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        self.workflows.base.default_disk.cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        self.workflows.base.default_disk.verify_scheduler()
    }
}

/// Rebuild failed disk results without involving any of the selected workflow types.
/// Given sources and corpus failures keep their original answers.
fn apply_identity_failure(
    lanes: Vec<DispatchLane>,
    raw_answers: Vec<Result<QueryReport, QueryError>>,
    reason: &QueryDiagnostic,
    round_tally: &mut QueryRoundTally,
) -> Vec<Result<QueryReport, QueryError>> {
    let mut total_failed = 0_i64;
    let mut rebuilt_reasons: BTreeMap<QueryDiagnostic, QueryNumber> = BTreeMap::new();
    let overridden: Vec<Result<QueryReport, QueryError>> = lanes
        .into_iter()
        .zip(raw_answers)
        .map(|(lane, answer)| {
            let final_answer = if lane == DispatchLane::Given {
                answer
            } else {
                match answer {
                    Err(
                        err @ (QueryError::PathNotText { .. }
                        | QueryError::Io {
                            what: FailedPort::Corpus,
                            ..
                        }),
                    ) => Err(err),
                    Ok(_) | Err(_) => Err(QueryError::Execution {
                        reason: reason.0.clone(),
                    }),
                }
            };
            if let Err(err) = &final_answer {
                total_failed = total_failed.saturating_add(1_i64);
                let key = QueryDiagnostic::from(err.to_string());
                let prev = rebuilt_reasons.get(&key).copied().unwrap_or_default();
                let _old = rebuilt_reasons.insert(key, QueryNumber(prev.0.saturating_add(1_i64)));
            }
            final_answer
        })
        .collect();
    round_tally.failed_calls = QueryNumber(total_failed);
    round_tally.refused = QueryNumber(total_failed);
    round_tally.reasons = rebuilt_reasons;
    overridden
}
