//! Resource-level declared-relation checks and lock-free multi-root query routing (`RootedQueryUseCaseImpl`).

use super::report::interface::ReportEntryServicePort;
use super::report::types::{ReportMode, RoundTally};
use super::run::connections;
use super::run::constants::{
    KEY_BINDINGS, KEY_BOUND_PROOFS, KEY_BULK_SCREEN_FILES, KEY_CALLS, KEY_CERTIFIED_PAIRS,
    KEY_DISTINCT_PAIRS, KEY_EMPTY, KEY_EVALUATED, KEY_FAILED_CALLS, KEY_LITERAL_POSITIONS,
    KEY_PARSES, KEY_PRODUCTIVE, KEY_PROGRAMS, KEY_READS, KEY_REFUSED, KEY_REQUESTS,
    KEY_REQUIREMENT_BINDINGS, KEY_REQUIREMENT_PROGRAMS, KEY_REUSED_BINDING_ENTRIES, KEY_SKIPPED,
    KEY_SOURCES, KEY_VISIT_PROJECTS, MISSING_ANSWER_MESSAGE, REPORT_PREFIX_ADMISSION_EPOCH,
    REPORT_PREFIX_CHECK_SESSION_LIVE, REPORT_PREFIX_TM_ROUND_COUNTS,
};
use super::run::errors::RegistrationError;
use core::cmp::Ordering;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::types::FileRelation;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, FailedPort, QueryCorpus, QueryDiagnostic, QueryReport, RunReport,
    RunRequest, SessionReportOutput,
};
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use std::collections::{BTreeMap, VecDeque};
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

/// Validates uniqueness and named-relation schema compatibility for an incoming language
/// declaration against already-registered languages.
pub(crate) fn check_declared_compatible(
    existing: &[DeclaredLanguage<'_>],
    incoming: &DeclaredLanguage<'_>,
) -> Result<LanguageNumber, RegistrationError> {
    if existing.iter().any(|entry| entry.name == incoming.name) {
        return Err(RegistrationError::DuplicateLanguage {
            name: incoming.name.clone(),
        });
    }
    for incoming_rel in incoming.relations {
        let incoming_name = RelationName::from(String::from(<&str>::from(incoming_rel.name)));
        let incoming_cols = relation_columns(incoming_rel);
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

/// Maximum number of distinct canonical repository roots retained in one `Linter`'s per-root
/// use-case table so long-lived linters scanning unbounded temporary directories cannot leak memory.
const MAX_RETAINED_ROOTS: usize = 64_usize;

/// Ordered key wrapper for deterministic root grouping in multi-root disk batches.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OrderedRoot(RootPath);

impl Ord for OrderedRoot {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.as_ref().cmp(other.0.as_ref())
    }
}

impl PartialOrd for OrderedRoot {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One request paired with its original batch position.
struct IndexedSlot {
    /// Original index in the caller's batch.
    index: Count,
    /// Caller request.
    request: BatchQueryRequest,
}

/// Cumulative counters previously observed on one `QueryUseCase` instance so delta per-round
/// tallies can be forwarded to the caller's report entry.
#[derive(Clone, Copy, Debug, Default)]
struct ObservedCumulative {
    /// Cumulative calls already delivered.
    calls: Count,
    /// Cumulative requests already delivered.
    requests: Count,
    /// Cumulative refused calls already delivered.
    refused: Count,
}

/// One summary line borrowed from a `CHECK_SESSION live` output string.
#[derive(Clone, Copy)]
struct ReportLine<'a>(&'a str);

/// Key token name inside a `CHECK_SESSION live` summary line.
#[derive(Clone, Copy)]
struct MetricKey(&'static str);

/// Parses one `key=value` count token from a `CHECK_SESSION live` summary line.
fn parse_kv_count(line: ReportLine<'_>, key: MetricKey) -> Count {
    for token in line.0.split_whitespace() {
        if let Some(raw) = token
            .strip_prefix(key.0)
            .and_then(|rest| rest.strip_prefix('='))
            && let Ok(val) = raw.parse::<usize>()
        {
            return Count::from(val);
        }
    }
    Count::from(0_usize)
}

/// Extracts the latest delta [`RoundTally`] from `output` relative to `prev`, updating `prev`.
fn extract_round_tally(
    output: &SessionReportOutput,
    prev: &mut ObservedCumulative,
) -> Option<RoundTally> {
    let SessionReportOutput::Line(text) = output else {
        return None;
    };
    let mut reused_binding_entries = Count::from(0_usize);
    let mut bulk_screen_files = Count::from(0_usize);
    let mut live_line = None;
    for raw_line in text.as_ref().lines() {
        let line = ReportLine(raw_line);
        if raw_line.starts_with(REPORT_PREFIX_ADMISSION_EPOCH) {
            reused_binding_entries = parse_kv_count(line, MetricKey(KEY_REUSED_BINDING_ENTRIES));
        } else if raw_line.starts_with(REPORT_PREFIX_TM_ROUND_COUNTS) {
            bulk_screen_files = parse_kv_count(line, MetricKey(KEY_BULK_SCREEN_FILES));
        } else if raw_line.starts_with(REPORT_PREFIX_CHECK_SESSION_LIVE) {
            live_line = Some(line);
        } else {
            // Unrecognized report line.
        }
    }
    let live = live_line?;
    let total_calls = parse_kv_count(live, MetricKey(KEY_CALLS));
    let total_requests = parse_kv_count(live, MetricKey(KEY_REQUESTS));
    let total_refused = parse_kv_count(live, MetricKey(KEY_FAILED_CALLS));
    let delta_calls = Count::from(usize::from(total_calls).saturating_sub(usize::from(prev.calls)));
    let delta_requests =
        Count::from(usize::from(total_requests).saturating_sub(usize::from(prev.requests)));
    let delta_refused =
        Count::from(usize::from(total_refused).saturating_sub(usize::from(prev.refused)));
    prev.calls = total_calls;
    prev.requests = total_requests;
    prev.refused = total_refused;
    Some(RoundTally {
        calls: delta_calls,
        requests: delta_requests,
        refused: delta_refused,
        programs: parse_kv_count(live, MetricKey(KEY_PROGRAMS)),
        bindings: parse_kv_count(live, MetricKey(KEY_BINDINGS)),
        sources: parse_kv_count(live, MetricKey(KEY_SOURCES)),
        reads: parse_kv_count(live, MetricKey(KEY_READS)),
        files: parse_kv_count(live, MetricKey(KEY_PARSES)),
        distinct_pairs: parse_kv_count(live, MetricKey(KEY_DISTINCT_PAIRS)),
        skipped: parse_kv_count(live, MetricKey(KEY_SKIPPED)),
        evaluated: parse_kv_count(live, MetricKey(KEY_EVALUATED)),
        productive: parse_kv_count(live, MetricKey(KEY_PRODUCTIVE)),
        empty: parse_kv_count(live, MetricKey(KEY_EMPTY)),
        refused_files: parse_kv_count(live, MetricKey(KEY_REFUSED)),
        reused_binding_entries,
        bulk_screen_files,
        bound_proofs: parse_kv_count(live, MetricKey(KEY_BOUND_PROOFS)),
        literal_positions: parse_kv_count(live, MetricKey(KEY_LITERAL_POSITIONS)),
        certified: parse_kv_count(live, MetricKey(KEY_CERTIFIED_PAIRS)),
        requirement_programs: parse_kv_count(live, MetricKey(KEY_REQUIREMENT_PROGRAMS)),
        requirement_bindings: parse_kv_count(live, MetricKey(KEY_REQUIREMENT_BINDINGS)),
        visit_projects: parse_kv_count(live, MetricKey(KEY_VISIT_PROJECTS)),
        reasons: BTreeMap::new(),
    })
}

/// Bounded map of canonical root keys to retained per-root `QueryUseCase` instances and their
/// previously observed cumulative session report counters.
struct RootTable<U> {
    /// Retained use cases keyed by canonical root path.
    entries: BTreeMap<OrderedRoot, Arc<U>>,
    /// Observed cumulative counters keyed by canonical root path.
    observed: BTreeMap<OrderedRoot, ObservedCumulative>,
    /// Insertion order for bounded eviction past [`MAX_RETAINED_ROOTS`].
    order: VecDeque<OrderedRoot>,
    /// Observed cumulative counters for the shared `given` use case.
    given_observed: ObservedCumulative,
}

impl<U> Default for RootTable<U> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            observed: BTreeMap::new(),
            order: VecDeque::new(),
            given_observed: ObservedCumulative::default(),
        }
    }
}

/// Lock-free-during-dispatch root router for `Linter`.
pub(crate) struct RootedQueryUseCaseImpl<U, B, R> {
    /// Dedicated use case for `Corpus::Given`-only batches (zero disk corpus work).
    given: U,
    /// Lightweight builder creating one per-root `QueryUseCase` from shared `Arc`-backed services.
    build_root: B,
    /// Bounded table of per-root use cases (locked only for nanoseconds during lookup/insert).
    roots: Mutex<RootTable<U>>,
    /// Pre-recorded build identification failure enforcing REQ-SDK-9 when present.
    unidentified_reason: Option<QueryDiagnostic>,
    /// Whether session reports are observed and forwarded.
    report_mode: ReportMode,
    /// Caller's session report entry.
    report: R,
}

impl<U, B, R> Debug for RootedQueryUseCaseImpl<U, B, R> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RootedQueryUseCaseImpl))
            .finish_non_exhaustive()
    }
}

impl<U, B, R> RootedQueryUseCaseImpl<U, B, R>
where
    B: Fn(RootPath) -> U + Send + Sync,
    R: ReportEntryServicePort,
{
    /// Builds a [`RootedQueryUseCaseImpl`] over its given-only use case, per-root builder, cache
    /// failure policy, and report entry.
    #[must_use = "wrap RootedQueryUseCaseImpl in LintEntryService before placing inside Linter"]
    pub(crate) fn new(
        given_use_case: U,
        build_root: B,
        unidentified_reason: Option<QueryDiagnostic>,
        report_mode: ReportMode,
        report: R,
    ) -> Self {
        Self {
            given: given_use_case,
            build_root,
            roots: Mutex::new(RootTable::default()),
            unidentified_reason,
            report_mode,
            report,
        }
    }

    /// Looks up or constructs the retained `QueryUseCase` for `root` without holding any lock
    /// during query execution.
    fn entry_for_root(&self, root: RootPath) -> Arc<U> {
        let key = OrderedRoot(root.clone());
        {
            let guard = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = guard.entries.get(&key) {
                return Arc::clone(existing);
            }
        }
        let created = Arc::new((self.build_root)(root));
        let mut guard = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.entries.get(&key) {
            return Arc::clone(existing);
        }
        if guard.entries.len() >= MAX_RETAINED_ROOTS
            && let Some(oldest) = guard.order.pop_front()
        {
            let _evicted = guard.entries.remove(&oldest);
            let _evicted_obs = guard.observed.remove(&oldest);
        }
        let _prev = guard.entries.insert(key.clone(), Arc::clone(&created));
        guard.order.push_back(key);
        created
    }

    /// Forwards one completed round's delta tally from `output` onto `self.report` when observed.
    fn forward_report_output(&self, root: Option<&OrderedRoot>, output: &SessionReportOutput) {
        if self.report_mode != ReportMode::Observed {
            return;
        }
        let tally = {
            let mut guard = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
            let prev = match root {
                Some(key) => guard.observed.entry(key.clone()).or_default(),
                None => &mut guard.given_observed,
            };
            extract_round_tally(output, prev)
        };
        if let Some(tally) = tally {
            let _delivery = self.report.report(&tally);
        }
    }
}

impl<U, B, R> QueryUseCase for RootedQueryUseCaseImpl<U, B, R>
where
    U: QueryUseCase,
    B: Fn(RootPath) -> U + Send + Sync,
    R: ReportEntryServicePort,
{
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        self.query_batch(vec![request])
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
        mut requests: Vec<BatchQueryRequest>,
    ) -> Vec<Result<QueryReport, QueryError>> {
        let mut distinct_roots: Vec<RootPath> = Vec::new();
        for request in &mut requests {
            if matches!(request.corpus, QueryCorpus::Disk(_))
                && let Some(candidate) = connections::canonical_root_key(&request.root)
            {
                request.root = PathBuf::from(candidate.as_ref());
                if !distinct_roots.contains(&candidate) {
                    distinct_roots.push(candidate);
                }
            }
        }

        let answers = if distinct_roots.is_empty() {
            let batch_answers = self.given.query_batch(requests);
            self.forward_report_output(None, &self.given.session_report());
            batch_answers
        } else if let [only_root] = distinct_roots.as_slice() {
            let key = OrderedRoot(only_root.clone());
            let entry = self.entry_for_root(only_root.clone());
            let batch_answers = entry.query_batch(requests);
            self.forward_report_output(Some(&key), &entry.session_report());
            batch_answers
        } else {
            let total = requests.len();
            let mut by_root: BTreeMap<OrderedRoot, Vec<IndexedSlot>> = BTreeMap::new();
            let mut non_disk: Vec<IndexedSlot> = Vec::new();
            for (idx, request) in requests.into_iter().enumerate() {
                let slot = IndexedSlot {
                    index: Count::from(idx),
                    request,
                };
                if matches!(slot.request.corpus, QueryCorpus::Disk(_))
                    && let Some(root_key) = connections::canonical_root_key(&slot.request.root)
                {
                    by_root.entry(OrderedRoot(root_key)).or_default().push(slot);
                } else {
                    non_disk.push(slot);
                }
            }

            let mut scattered: Vec<Option<Result<QueryReport, QueryError>>> =
                std::iter::repeat_with(|| None).take(total).collect();

            if !non_disk.is_empty() {
                let (indices, batch): (Vec<Count>, Vec<BatchQueryRequest>) = non_disk
                    .into_iter()
                    .map(|slot| (slot.index, slot.request))
                    .unzip();
                let batch_answers = self.given.query_batch(batch);
                self.forward_report_output(None, &self.given.session_report());
                for (idx, answer) in indices.iter().zip(batch_answers) {
                    if let Some(cell) = scattered.get_mut(usize::from(*idx)) {
                        *cell = Some(answer);
                    }
                }
            }

            for (key, slots) in by_root {
                let entry = self.entry_for_root(key.0.clone());
                let (indices, batch): (Vec<Count>, Vec<BatchQueryRequest>) = slots
                    .into_iter()
                    .map(|slot| (slot.index, slot.request))
                    .unzip();
                let batch_answers = entry.query_batch(batch);
                self.forward_report_output(Some(&key), &entry.session_report());
                for (idx, answer) in indices.iter().zip(batch_answers) {
                    if let Some(cell) = scattered.get_mut(usize::from(*idx)) {
                        *cell = Some(answer);
                    }
                }
            }

            scattered
                .into_iter()
                .map(|slot| {
                    slot.unwrap_or_else(|| {
                        Err(QueryError::Execution {
                            reason: String::from(MISSING_ANSWER_MESSAGE),
                        })
                    })
                })
                .collect()
        };

        let Some(reason) = self.unidentified_reason.as_ref() else {
            return answers;
        };
        answers
            .into_iter()
            .map(|answer| match answer {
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
            })
            .collect()
    }

    fn rows(&self, mut request: RunRequest) -> Result<RunReport, QueryError> {
        let root = if let Some(canonical) = connections::canonical_root_key(&request.root) {
            request.root = PathBuf::from(canonical.as_ref());
            canonical
        } else {
            RootPath::from(request.root.to_string_lossy().into_owned())
        };
        let entry = self.entry_for_root(root);
        entry.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        self.given.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        self.given.session_report()
    }
}
