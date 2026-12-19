//! The fake of the `check` port: what the core's tests stand in for it with.
use super::super::interface::CheckOutboundPort;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{NameRef, RelationLookup};
use ryo_relations::description::types::RelationName;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{
    CallBinding, CheckCatalogs, CheckedQuery, InputChecks, ModuleChecks, QueryRequest, QuerySummary,
};
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::program::types::{WrittenEmit, WrittenProgram};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, Linking, QueryOrigin, QuerySourceId, QuerySpan, QueryText, QueryTrace,
    QueryView, StepIdentified, StepName, StepSpelling,
};
use ryo_table::table::types::{ColumnName, Count};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

/// Local zero-cost measurement kit for building real checked queries in tests.
#[derive(Clone, Copy, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Assembles the relation catalog with its vocabulary.
pub(crate) fn relations<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments,
{
    let description = ryo_relations::description::factory::new(kit.clone());
    let terms = ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(
            kit.clone(),
        ),
    );
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(description, terms, cells, writer, form, kit)
}

/// Assembles the operator catalog.
pub(crate) fn operators<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
where
    I: Instruments,
{
    ryo_operators::operator_catalog::factory::new(
        ryo_operators::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit,
    )
}

/// Builds a real RyoQL front-check service for adapter tests and fixture construction.
pub(crate) fn real_check_service() -> impl CheckServicePort {
    let kit = NoopInstruments;
    let grammar = ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(ryo_ryoql::query_tokens::factory::new(kit), kit),
            ryo_ryoql::query_tokens::factory::new(kit),
            kit,
        ),
        ryo_ryoql::program::factory::new(kit),
        kit,
    );
    let reader = ryo_ryoql::ryo_ql_syntax::factory::new(grammar, kit);
    ryo_ryoql::check::factory::new(
        reader,
        CheckCatalogs {
            catalog: relations(kit),
            operators: operators(kit),
            operation_shapes: ryo_ryoql::operation_shapes::factory::new(operators(kit), kit),
        },
        InputChecks {
            conditions: ryo_ryoql::kind_conditions::factory::new(kit),
            inputs: ryo_ryoql::observation_inputs::factory::new(kit),
            validation: ryo_ryoql::validation::factory::new(relations(kit), operators(kit), kit),
        },
        ModuleChecks {
            checking: ryo_ryoql::checking::factory::new(kit),
            expanding: ryo_ryoql::expanding::factory::new(kit),
            linking: ryo_ryoql::linking::factory::new(kit),
            rooting: ryo_ryoql::rooting::factory::new(operators(kit), kit),
        },
        CallBinding {
            binding: ryo_ryoql::fragment_binding::factory::new(kit),
            remapping: ryo_ryoql::remapping::factory::new(kit),
        },
        kit,
    )
}

/// Exercise the check adapter's front-check operation with a real checker.
pub(crate) fn real_check_run()
-> impl Fn(QueryRequest) -> Result<CheckedQuery, CheckError> + Send + Sync {
    let service = real_check_service();
    move |request| service.check(request)
}

/// Exercise the check adapter's summary operation with a real checker.
pub(crate) fn real_check_summary() -> impl Fn(&CheckedQuery) -> QuerySummary + Send + Sync {
    let service = real_check_service();
    move |checked| service.summary(checked)
}

/// Exercise the check adapter's locate operation with a real checker.
pub(crate) fn real_check_locate()
-> impl Fn(&CheckedQuery, QueryView<'_>) -> Attribution + Send + Sync {
    let service = real_check_service();
    move |checked, word| service.locate(checked, word)
}

/// Recorded collaborator crossing step for cross-port call-order proofs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallStep {
    /// `LanguagePort::kind_vocabularies`.
    Kinds,
    /// `LanguagePort::connections`.
    Connections,
    /// `CheckOutboundPort::check`.
    Check,
    /// `JudgeOutboundPort::judge`.
    Judge,
    /// `CheckOutboundPort::locate`.
    Locate,
    /// `CheckOutboundPort::summary`.
    Summary,
}

/// Shared call log recorded by scripted fakes in unit tests.
#[derive(Clone, Default)]
pub(crate) struct CallLog {
    /// Ordered sequence of recorded collaborator steps.
    entries: Arc<Mutex<Vec<CallStep>>>,
}

impl CallLog {
    /// Appends one collaborator step to the log.
    pub(crate) fn push(&self, step: CallStep) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(step);
    }

    /// Returns a cloned snapshot of all recorded steps.
    pub(crate) fn snapshot(&self) -> Vec<CallStep> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Clears the recorded steps before the next request.
    pub(crate) fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

/// One root-text-keyed check response for [`CheckFake::by_root`].
pub(crate) struct RootAnswer {
    /// Exact root query text to match.
    root: QueryText,
    /// Scripted front-check result for this root.
    answer: Result<CheckedQuery, CheckError>,
}

impl RootAnswer {
    /// Creates one root-keyed scripted response.
    pub(crate) const fn new(root: QueryText, answer: Result<CheckedQuery, CheckError>) -> Self {
        Self { root, answer }
    }
}

/// Scripted locate policy honoring either a fixed fallback or word-specific attributions.
pub(crate) enum LocatePolicy {
    /// Returns the same attribution for any word.
    Always(Attribution),
    /// Matches exact kind words; returns `Attribution::Unlocated` for unscripted words.
    ByWord(Vec<(String, Attribution)>),
}

/// Scripted fake together with handles for inspecting captured requests, locate counts, and words.
pub(crate) struct ScriptedCheck {
    /// The `CheckOutboundPort` fake instance.
    fake: CheckFake,
    /// Requests received by `check`.
    asked: Arc<Mutex<Vec<QueryRequest>>>,
    /// Count of `locate` invocations.
    located: Arc<Mutex<Count>>,
    /// Exact words passed to `locate`.
    located_words: Arc<Mutex<Vec<String>>>,
}

impl ScriptedCheck {
    /// Splits this bundle into its fake and inspection handles.
    pub(crate) fn into_fake(self) -> CheckFake {
        self.fake
    }

    /// Borrows the captured `check` requests handle.
    pub(crate) fn asked(&self) -> Arc<Mutex<Vec<QueryRequest>>> {
        Arc::clone(&self.asked)
    }

    /// Borrows the recorded `locate` count handle.
    pub(crate) fn located(&self) -> Arc<Mutex<Count>> {
        Arc::clone(&self.located)
    }

    /// Borrows the captured `locate` words handle.
    pub(crate) fn located_words(&self) -> Arc<Mutex<Vec<String>>> {
        Arc::clone(&self.located_words)
    }
}

/// One in-memory check record retained by [`CheckFake::in_memory`].
struct InMemoryRecord {
    /// Relations read in first-use order.
    relations: Vec<RelationName>,
    /// Operators written in first-use order.
    operators: Vec<OperatorName>,
    /// Every `kind = "<word>"` comparison found in the root source.
    kind_sites: Vec<(String, QuerySpan)>,
}

/// Scans `source` for `from "<relation>"` reads and returns `(name, span)` pairs in order.
fn scan_from_relations(source: &str) -> Vec<(String, QuerySpan)> {
    let mut found = Vec::new();
    let needle = "from \"";
    let mut cursor = 0_usize;
    while let Some(offset) = source.get(cursor..).and_then(|tail| tail.find(needle)) {
        let name_start = cursor + offset + needle.len();
        let Some(end_rel) = source.get(name_start..).and_then(|tail| tail.find('"')) else {
            break;
        };
        let name_end = name_start + end_rel;
        if let Some(name) = source.get(name_start..name_end) {
            found.push((
                name.to_owned(),
                QuerySpan {
                    start: ByteOffset::from(name_start.saturating_sub(1_usize)),
                    end: ByteOffset::from(name_end + 1_usize),
                },
            ));
        }
        cursor = name_end + 1_usize;
    }
    found
}

/// Scans `source` for `kind = "<word>"` comparisons and returns `(word, span)` pairs in order.
fn scan_kind_comparisons(source: &str) -> Vec<(String, QuerySpan)> {
    let mut found = Vec::new();
    let needle = "kind = \"";
    let mut cursor = 0_usize;
    while let Some(offset) = source.get(cursor..).and_then(|tail| tail.find(needle)) {
        let start = cursor + offset;
        let word_start = start + needle.len();
        let Some(end_rel) = source.get(word_start..).and_then(|tail| tail.find('"')) else {
            break;
        };
        let word_end = word_start + end_rel;
        if let Some(word) = source.get(word_start..word_end) {
            found.push((
                word.to_owned(),
                QuerySpan {
                    start: ByteOffset::from(start),
                    end: ByteOffset::from(word_end + 1_usize),
                },
            ));
        }
        cursor = word_end + 1_usize;
    }
    found
}

/// Scans `source` for written operator keywords in first-use order.
fn scan_operators(source: &str) -> Vec<OperatorName> {
    let keywords: [(&str, OperatorName); 6] = [
        ("select ", OperatorName::Select),
        ("join ", OperatorName::Join),
        ("project(", OperatorName::Project),
        ("union(", OperatorName::Union),
        ("antijoin(", OperatorName::Antijoin),
        ("extend(", OperatorName::Extend),
    ];
    let mut positions: Vec<(usize, OperatorName)> = keywords
        .into_iter()
        .filter_map(|(needle, op)| source.find(needle).map(|pos| (pos, op)))
        .collect();
    positions.sort_by_key(|(pos, _)| *pos);
    positions.into_iter().map(|(_, op)| op).collect()
}

/// Returns true if `relation` is a built-in catalog, hosted, named, or observation relation.
fn relation_is_known(relation: &str, request: &QueryRequest) -> bool {
    matches!(
        relations(NoopInstruments).relation_named(NameRef::from(relation)),
        RelationLookup::Found(_)
    ) || request
        .named
        .iter()
        .any(|schema| schema.name.as_ref() == relation)
        || request
            .hosted
            .iter()
            .any(|hosted| hosted.name.as_ref() == relation)
        || request
            .observations
            .iter()
            .any(|obs| obs.name.as_ref() == relation)
}

/// Builds a synthetic [`CheckedQuery`] keyed by `id` without invoking `CheckService`.
fn synthetic_checked_query(id: usize, request: QueryRequest) -> CheckedQuery {
    let emit_span = QuerySpan {
        start: ByteOffset::from(id),
        end: ByteOffset::from(id),
    };
    let program = WrittenProgram {
        linked: Linking::Linked,
        imports: Vec::new(),
        origins: Vec::new(),
        fragment_contracts: Vec::new(),
        step_origins: BTreeMap::new(),
        emit_origin: Attribution::Unlocated,
        parameters: Vec::new(),
        steps: Vec::new(),
        observations: Vec::new(),
        emit: WrittenEmit {
            step: StepName(
                StepSpelling::from(format!("fake_step_{id}")),
                StepIdentified::Unassigned,
            ),
            subject: ColumnName::from(String::from("id")),
            key: vec![ColumnName::from(String::from("id"))],
            span: emit_span,
        },
    };
    CheckedQuery {
        source: QuerySourceId::from(QueryView::from("<query>")),
        root: program.clone(),
        modules: ParsedModules::default(),
        linked: program,
        parameters: Vec::new(),
        observations: request.observations,
        hosted: request.hosted,
        named: request.named,
    }
}

/// Behaviour mode of [`CheckFake`].
enum Mode {
    /// Genuine in-memory fake verifying relations, summaries, and `locate` semantics without `CheckService`.
    InMemory {
        /// Optional shared cross-port call log.
        log: Option<CallLog>,
        /// Checked records keyed by `CheckedQuery.root.emit.span.start`.
        records: Mutex<Vec<InMemoryRecord>>,
    },
    /// Replays scripted responses and records observed requests.
    Scripted {
        /// Shared cross-port call log.
        log: Option<CallLog>,
        /// Scripted check results matched by root query text.
        by_root: Vec<RootAnswer>,
        /// FIFO check answers when `by_root` does not match.
        answers: Mutex<VecDeque<Result<CheckedQuery, CheckError>>>,
        /// FIFO summaries returned on success.
        summaries: Mutex<VecDeque<QuerySummary>>,
        /// Captured requests passed to `check`.
        asked: Arc<Mutex<Vec<QueryRequest>>>,
        /// Word-aware attribution policy returned by `locate`.
        locate: LocatePolicy,
        /// Count of `locate` calls.
        located: Arc<Mutex<Count>>,
        /// Captured words passed to `locate`.
        located_words: Arc<Mutex<Vec<String>>>,
    },
}

/// What the core's tests stand in for `check` with.
pub(crate) struct CheckFake {
    /// Selected execution mode.
    mode: Mode,
}

impl CheckFake {
    /// Builds a genuine in-memory fake satisfying the `CheckOutboundPort` contract without `CheckService`.
    pub(crate) fn in_memory() -> Self {
        Self::in_memory_with_log(None)
    }

    /// Builds a genuine in-memory fake with an optional shared call log.
    pub(crate) fn in_memory_with_log(log: Option<CallLog>) -> Self {
        Self {
            mode: Mode::InMemory {
                log,
                records: Mutex::new(Vec::new()),
            },
        }
    }

    /// Builds a scripted fake for use-case tests with a fixed `locate` attribution.
    pub(crate) fn scripted(
        log: Option<CallLog>,
        answers: Vec<Result<CheckedQuery, CheckError>>,
        summaries: Vec<QuerySummary>,
        place: Attribution,
    ) -> ScriptedCheck {
        Self::scripted_with_locate(log, answers, summaries, LocatePolicy::Always(place))
    }

    /// Builds a scripted fake whose `locate` honors the requested kind word.
    pub(crate) fn scripted_with_locate(
        log: Option<CallLog>,
        answers: Vec<Result<CheckedQuery, CheckError>>,
        summaries: Vec<QuerySummary>,
        locate: LocatePolicy,
    ) -> ScriptedCheck {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let located = Arc::new(Mutex::new(Count::from(0_usize)));
        let located_words = Arc::new(Mutex::new(Vec::new()));
        let fake = Self {
            mode: Mode::Scripted {
                log,
                by_root: Vec::new(),
                answers: Mutex::new(answers.into()),
                summaries: Mutex::new(summaries.into()),
                asked: Arc::clone(&asked),
                locate,
                located: Arc::clone(&located),
                located_words: Arc::clone(&located_words),
            },
        };
        ScriptedCheck {
            fake,
            asked,
            located,
            located_words,
        }
    }

    /// Builds a scripted fake that selects check answers by exact root text.
    pub(crate) fn by_root(
        log: Option<CallLog>,
        by_root: Vec<RootAnswer>,
        summaries: Vec<QuerySummary>,
        place: Attribution,
    ) -> Self {
        Self {
            mode: Mode::Scripted {
                log,
                by_root,
                answers: Mutex::new(VecDeque::new()),
                summaries: Mutex::new(summaries.into()),
                asked: Arc::new(Mutex::new(Vec::new())),
                locate: LocatePolicy::Always(place),
                located: Arc::new(Mutex::new(Count::from(0_usize))),
                located_words: Arc::new(Mutex::new(Vec::new())),
            },
        }
    }
}

impl CheckOutboundPort for CheckFake {
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError> {
        match &self.mode {
            Mode::InMemory { log, records } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Check);
                }
                let source = <&str>::from(QueryView::from(&request.text)).to_owned();
                let mut relations_found = Vec::new();
                let catalog = relations(NoopInstruments);
                for (name, span) in scan_from_relations(&source) {
                    if !relation_is_known(&name, &request) {
                        return Err(CheckError::UnknownRelation {
                            name: RelationName::from(name),
                            span,
                        });
                    }
                    let is_catalog_or_named = matches!(
                        catalog.relation_named(NameRef::from(name.as_str())),
                        RelationLookup::Found(_)
                    ) || request
                        .named
                        .iter()
                        .any(|schema| schema.name.as_ref() == name);
                    if is_catalog_or_named {
                        let rel_name = RelationName::from(name);
                        if !relations_found.contains(&rel_name) {
                            relations_found.push(rel_name);
                        }
                    }
                }
                let operators = scan_operators(&source);
                let kind_sites = scan_kind_comparisons(&source);
                let mut guard = records.lock().unwrap_or_else(PoisonError::into_inner);
                let id = guard.len();
                guard.push(InMemoryRecord {
                    relations: relations_found,
                    operators,
                    kind_sites,
                });
                drop(guard);
                Ok(synthetic_checked_query(id, request))
            }
            Mode::Scripted {
                log,
                by_root,
                answers,
                asked,
                ..
            } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Check);
                }
                let root_text = <&str>::from(QueryView::from(&request.text)).to_owned();
                asked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request);
                if let Some(entry) = by_root
                    .iter()
                    .find(|entry| entry.root.as_ref() == root_text)
                {
                    return entry.answer.clone();
                }
                answers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front()
                    .expect("CheckFake scripted check answers exhausted")
            }
        }
    }

    fn summary(&self, checked: &CheckedQuery) -> QuerySummary {
        match &self.mode {
            Mode::InMemory { log, records } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Summary);
                }
                let id = usize::from(checked.root.emit.span.start);
                let guard = records.lock().unwrap_or_else(PoisonError::into_inner);
                let record = guard
                    .get(id)
                    .expect("CheckFake::summary called with unchecked query");
                QuerySummary {
                    relations: record.relations.clone(),
                    operators: record.operators.clone(),
                }
            }
            Mode::Scripted { log, summaries, .. } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Summary);
                }
                summaries
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front()
                    .expect("CheckFake scripted summary answers exhausted")
            }
        }
    }

    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        match &self.mode {
            Mode::InMemory { log, records } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Locate);
                }
                let id = usize::from(checked.root.emit.span.start);
                let needle = <&str>::from(word);
                let guard = records.lock().unwrap_or_else(PoisonError::into_inner);
                let record = guard
                    .get(id)
                    .expect("CheckFake::locate called with unchecked query");
                let mut matches = record
                    .kind_sites
                    .iter()
                    .filter(|(candidate, _)| candidate == needle);
                let Some((_, span)) = matches.next() else {
                    return Attribution::Unlocated;
                };
                if matches.next().is_some() {
                    return Attribution::Unlocated;
                }
                Attribution::Located(QueryOrigin {
                    source_id: checked.source.clone(),
                    span: *span,
                    trace: QueryTrace::from(Vec::new()),
                })
            }
            Mode::Scripted {
                log,
                locate,
                located,
                located_words,
                ..
            } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Locate);
                }
                let needle = <&str>::from(word);
                located_words
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(needle.to_owned());
                let mut count = located.lock().unwrap_or_else(PoisonError::into_inner);
                *count = Count::from(usize::from(*count) + 1_usize);
                match locate {
                    LocatePolicy::Always(place) => place.clone(),
                    LocatePolicy::ByWord(entries) => entries
                        .iter()
                        .find(|(candidate, _)| candidate == needle)
                        .map_or(Attribution::Unlocated, |(_, place)| place.clone()),
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
