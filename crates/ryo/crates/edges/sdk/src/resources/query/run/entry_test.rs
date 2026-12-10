//! Unit tests for `query::run`, `Linter`, `WorkerPool`, `Measured`, and `SdkRefusal`.

use super::composition::SdkRefusal;
use super::entry::run as run_query;
use super::types::{Linter, WorkerPool};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::Measured;
use instrumentation::{
    Instruments, MeasurementCount, Off as InstrumentsOff, OutcomeName, PointName,
};
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Cells as _, CellsService, Connection as _, ConnectionService,
    Coverage, Demand, Dictionary, ElementForm, Expansions, FieldNames, FileCompleteness, FileFacts,
    FileRelation, FileRows, FileTree, FileTreeWriter, FileVisit, Fill, FillCompleteness, Fillers,
    FixedNames, Function, FunctionRow, GivenProjectInventory, Intern as _, KindBits, LanguageBuild,
    LanguageName, LanguageNaming, LanguageRegistration as _, ManifestName, NO_FIELD, NameText,
    NamedRequest, NumberedWalk, ObservedEntries, Offset, OptionalCapability,
    ParseConfigurationIdentity, Position, PrimaryFileRole, ProjectEngine, ProjectEntries,
    ProjectError, ProjectFileRows, ProjectRequest, ProjectSearchScope, ProjectUse, Recognition,
    Relation, RelationNeeds, RenderOutcome, RenderRequest, Resolved, Rows, SkippedDirectory,
    SourcePath, SourceWords, Symbol, SyntaxCompleteness, TableFill, TextBytes, TextCarriage,
    TreeRead as _, TreeWrite as _, UnknownName, WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::outbound::scheduler::types::{JobNumber, Spread};
use ryo_query::{
    ClosedInventory, Corpus, CorpusListing, MemoryBudget, MemoryBytes, ProjectAuthorityInputs,
    QueryError, QueryReport, QueryRequest, Refusal, RefusalPort as _, RepositorySource, RowLimit,
    RowsError, RunRequest, SchedulerError, SchedulerPort, SourceLanguage, WorkerCount,
};
use ryo_relations::{Description as _, DescriptionService, FileId, Provenance, RowWriter};
use ryo_ryoql::{
    Attribution, ByteOffset, QuerySpan, QueryText, RefusalMessage, RefusedKind, RefusedQuery,
    RyoQlQuery,
};
use ryo_table::Count;
use ryo_tree::FieldCode;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{ValidateError, ValidateReport, ValidateRequest};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Compile-time proof that `T: Send + Sync`.
const fn assert_send_sync<T>()
where
    T: Send + Sync,
{
}

/// Local counting scheduler recording every dispatched job and owner callback.
#[derive(Clone, Default)]
struct CountingScheduler {
    /// Total jobs executed through `spread`.
    jobs: Arc<AtomicUsize>,
    /// Total owner-thread callbacks executed through `on_owner`.
    owner_calls: Arc<AtomicUsize>,
}

impl SchedulerPort for CountingScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let mut values = Vec::with_capacity(jobs.len());
        for (idx, job) in jobs.into_iter().enumerate() {
            let _prev = self.jobs.fetch_add(1_usize, Ordering::Relaxed);
            let num = JobNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            values.push(work(num, job));
        }
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        let _prev = self.owner_calls.fetch_add(1_usize, Ordering::Relaxed);
        Ok(work())
    }
}

/// One completed instrumentation span captured by [`RecordingKit`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordedPoint {
    /// Name of the left measuring point.
    name: String,
    /// Ordered `(count_name, count_value)` pairs passed to `leave`.
    counts: Vec<(String, u64)>,
}

/// Local recording measurement kit capturing every left point and its row counts.
#[derive(Clone, Default)]
struct RecordingKit {
    /// Completed point entries in leave order.
    log: Arc<Mutex<Vec<RecordedPoint>>>,
}

impl Instruments for RecordingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let pairs: Vec<(String, u64)> = counts
            .iter()
            .map(|entry| {
                (
                    String::from(<&str>::from(entry.name)),
                    u64::from(entry.value),
                )
            })
            .collect();
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedPoint {
                name: String::from(<&str>::from(start)),
                counts: pairs,
            });
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Scripted `QueryUseCase` double counting invocations and returning one report then one refusal.
struct ScriptedQueryUseCase {
    /// Number of times `query()` was invoked.
    calls: Arc<AtomicUsize>,
}

impl QueryUseCase for ScriptedQueryUseCase {
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        requests
            .into_iter()
            .enumerate()
            .map(|(idx, _)| {
                if idx == 0_usize {
                    Ok(QueryReport::default())
                } else {
                    Err(QueryError::Execution {
                        reason: ryo_query::Message::from("scripted refusal"),
                    })
                }
            })
            .collect()
    }
}

/// Scripted `ValidateUseCase` returning a fixed verdict for testing `SdkRefusal`.
struct ScriptedValidator {
    /// Canned response returned on every `validate()` call.
    response: Result<ValidateReport, ValidateError>,
}

impl ValidateUseCase for ScriptedValidator {
    fn validate(&self, _request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        self.response.clone()
    }
}

/// Scenario exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum RunCase {
    /// `Linter` and `WorkerPool` are `Send + Sync`, default pool builds, and empty `lint` returns empty.
    SendSyncAndEmptyLint,
    /// `Measured::query` skips empty input and forwards one ordered batch with counts.
    MeasuredForwarding,
    /// `SdkRefusal` preserves `Refused`, `Uncompilable`, `UnknownKind`, and maps `Ok` to `Unspanned`.
    RefusalMapping,
    /// `WorkerPool::over` dispatches work on the caller's scheduler.
    WorkerPoolOverRunsOnCallerScheduler,
    /// `query::run` executes a `filesystem.file` query over a real temporary repository.
    RunSucceedsOverDiskRepo,
    /// `query::run` refuses a malformed query with `RowsError::Query`.
    RunRefusesInvalidQuery,
    /// `query::run` enforces a 1-byte resident memory budget with `RowsError::MemoryBudgetExceeded`.
    RunEnforcesTinyMemoryBudget,
}

/// Error kind checked for refusal cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunCaseError {
    /// Query validation refusal.
    Query,
    /// Resident memory budget exceeded.
    MemoryBudgetExceeded,
}

/// Input type alias matching the `entry-test` template.
type Input = RunCase;
/// Output value type alias matching the `entry-test` template.
type Value = bool;
/// Failure type alias matching the `entry-test` template.
type Failure = RunCaseError;

/// Rows proving `query::run`, `Linter`, `WorkerPool`, `Measured`, and `SdkRefusal`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName(
            "Linter and WorkerPool are Send + Sync, try_default builds, and empty lint returns empty",
        ),
        word: Word::Succeeds,
        input: || RunCase::SendSyncAndEmptyLint,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("Measured skips empty batches and forwards one ordered batch with counts"),
        word: Word::Succeeds,
        input: || RunCase::MeasuredForwarding,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("SdkRefusal maps Refused, Uncompilable, UnknownKind, and Ok"),
        word: Word::Succeeds,
        input: || RunCase::RefusalMapping,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("WorkerPool::over runs lint owner dispatch on caller scheduler"),
        word: Word::Succeeds,
        input: || RunCase::WorkerPoolOverRunsOnCallerScheduler,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("query::run returns tabular rows over a disk repository"),
        word: Word::Succeeds,
        input: || RunCase::RunSucceedsOverDiskRepo,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("query::run refuses an invalid query"),
        word: Word::Refuses,
        input: || RunCase::RunRefusesInvalidQuery,
        expect: Expect::Error(RunCaseError::Query),
    },
    Case {
        name: CaseName("query::run refuses when resident memory exceeds a 1-byte budget"),
        word: Word::Refuses,
        input: || RunCase::RunEnforcesTinyMemoryBudget,
        expect: Expect::Error(RunCaseError::MemoryBudgetExceeded),
    },
];

/// Builds a minimal `QueryRequest` targeting `root` and `corpus`.
fn empty_request(root: PathBuf, corpus: Corpus) -> QueryRequest {
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root,
        project_search_scope: ProjectSearchScope::default(),
        rules: BTreeMap::new(),
        files: Vec::new(),
        hosted: Vec::new(),
        corpus,
        beside: Vec::new(),
    }
}

/// Checks `Send + Sync`, `WorkerPool::try_default`, and empty-batch short-circuit.
fn check_send_sync_and_empty_lint() -> bool {
    assert_send_sync::<Linter>();
    assert_send_sync::<WorkerPool>();
    let kit = RecordingKit::default();
    let pool = WorkerPool::try_default(kit.clone()).expect("default rayon pool");
    let linter = Linter::instrumented(
        LanguageRegistrations::default(),
        pool,
        crate::resources::query::cache::entry::off(),
        kit.clone(),
        crate::resources::query::report::entry::off(),
    );
    let answers = linter.lint(Vec::new());
    let events = kit.log.lock().unwrap_or_else(PoisonError::into_inner);
    let has_new = events.iter().any(|entry| entry.name == "sdk.linter.new");
    let has_lint = events.iter().any(|entry| entry.name == "sdk.linter.lint");
    answers.is_empty() && has_new && !has_lint
}

/// Checks `Measured::query` empty bypass and single ordered batch forwarding.
fn check_measured_forwarding() -> bool {
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = RecordingKit::default();
    let measured = Measured {
        inner: ScriptedQueryUseCase {
            calls: Arc::clone(&calls),
        },
        kit: kit.clone(),
    };
    assert_eq!(measured.query(Vec::new()).len(), 0_usize);
    assert_eq!(calls.load(Ordering::Relaxed), 0_usize);

    let batch = vec![
        empty_request(PathBuf::from("."), Corpus::Given(Vec::new())),
        empty_request(PathBuf::from("."), Corpus::Given(Vec::new())),
    ];
    let answers = measured.query(batch);
    let events = kit.log.lock().unwrap_or_else(PoisonError::into_inner);
    calls.load(Ordering::Relaxed) == 1_usize
        && answers.len() == 2_usize
        && answers[0] == Ok(QueryReport::default())
        && matches!(answers[1], Err(QueryError::Execution { .. }))
        && events.len() == 1_usize
        && events[0].name == "sdk.linter.lint"
        && events[0].counts
            == vec![
                (String::from("rows_in"), 2_u64),
                (String::from("rows_out"), 2_u64),
            ]
}

/// Checks `SdkRefusal` mapping for all four `ValidateUseCase` outcomes.
fn check_refusal_mapping() -> bool {
    let query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
    )))
    .expect("valid query");
    let span = QuerySpan {
        start: ByteOffset::from(4_usize),
        end: ByteOffset::from(10_usize),
    };
    let refused_query = RefusedQuery {
        kind: RefusedKind::Type,
        message: RefusalMessage::from(String::from("type mismatch")),
        span,
        origin: Attribution::Unlocated,
    };
    let from_refused = SdkRefusal::new(ScriptedValidator {
        response: Err(ValidateError::Refused {
            error: refused_query.clone(),
        }),
    })
    .refusal(&query, &[]);
    let from_uncompilable = SdkRefusal::new(ScriptedValidator {
        response: Err(ValidateError::Uncompilable {
            error: refused_query.clone(),
        }),
    })
    .refusal(&query, &[]);
    let from_unknown_kind = SdkRefusal::new(ScriptedValidator {
        response: Err(ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Unlocated,
            span,
        }),
    })
    .refusal(&query, &[]);
    let from_ok = SdkRefusal::new(ScriptedValidator {
        response: Ok(ValidateReport {
            steps: ryo_operators::StepCount::from(1_u64),
            relations: Vec::new(),
            operators: Vec::new(),
        }),
    })
    .refusal(&query, &[]);
    from_refused == Refusal::Spanned(refused_query.clone())
        && from_uncompilable == Refusal::Spanned(refused_query)
        && from_unknown_kind
            == Refusal::Spanned(RefusedQuery {
                kind: RefusedKind::Invalid,
                message: RefusalMessage::from(String::from("unknown kind")),
                span,
                origin: Attribution::Unlocated,
            })
        && from_ok == Refusal::Unspanned
}

/// Checks `WorkerPool::over` dispatches through the caller's scheduler.
fn check_worker_pool_over() -> bool {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("hello.txt"), "hello").expect("write file");
    let scheduler = CountingScheduler::default();
    let pool = WorkerPool::over(scheduler.clone(), WorkerCount::from(2_u32));
    let linter = Linter::new(
        LanguageRegistrations::default(),
        pool,
        crate::resources::query::cache::entry::off(),
    );
    let request = empty_request(
        dir.path().to_path_buf(),
        Corpus::Disk(CorpusListing::Walked),
    );
    let answers = linter.lint(vec![request]);
    answers.len() == 1_usize
        && answers[0] == Ok(QueryReport::default())
        && scheduler.owner_calls.load(Ordering::Relaxed) >= 1_usize
}

/// Minimal real `WalkUseCase` recognizing `.mini` files and emitting one `FunctionRow` per
/// whitespace-delimited token.
#[derive(Clone, Copy, Default)]
struct MiniWalk;

/// Per-file state lent to `MiniWalk`'s fillers.
struct MiniFileState<'f> {
    /// Finished syntax tree for this file.
    tree: &'f FileTree,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
}

/// Filler writing `FunctionRow`s from every token of kind `2`.
struct MiniFunctionItem;

ryo_language::fills! {
    MiniFunctionItem => Function, walk(MiniWalk) |file, words, rows| {
        for idx in 0_usize..usize::from(file.tree.element_count()) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if file.tree.form_of(at) == ElementForm::Token
                && file.tree.kind_of(at) == KindBits::from(2_u16)
            {
                let span = file.tree.span_of(at);
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(words.intern(TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
    }
}

macro_rules! all_but_mini_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}

macro_rules! all_but_mini {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_mini_entry!($module $row); )* )*
    };
}

impl Fillers for MiniWalk {
    type File<'f> = MiniFileState<'f>;
    ryo_language::each_relation!(all_but_mini);

    fn function(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ConnectionService.filled::<MiniFunctionItem>(file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::Function
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _source: ByteSlice<'_>,
        out: &mut Bytes,
    ) {
        *out = Bytes::default();
    }

    fn render(
        _file: &mut Self::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(2_u16) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
            ]),
            fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
            fixed: FixedNames(vec![NameText::from("fn")]),
        }
    }
}

impl WalkUseCase for MiniWalk {
    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(3_usize.to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"mini-v1")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
        if std::path::Path::new(path.as_ref())
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mini"))
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
        let mut idx = 0_usize;
        while idx < raw.len() {
            while raw.get(idx).is_some_and(u8::is_ascii_whitespace) {
                idx += 1_usize;
            }
            let start = idx;
            while raw.get(idx).is_some_and(|byte| !byte.is_ascii_whitespace()) {
                idx += 1_usize;
            }
            if let Some(token) = raw.get(start..idx)
                && !token.is_empty()
            {
                tree.token(
                    KindBits::from(2_u16),
                    FieldCode::from(1_u16),
                    Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                    Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                );
            }
        }
        tree.leave_node(end);
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = MiniFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        let mut facts =
            ConnectionService.file_source::<Self, InstrumentsOff>(&mut state, &InstrumentsOff);
        visit.visit(FileFacts {
            file: request.file,
            path: request.path,
            tree: finished,
            source: request.source,
            facts: &mut facts,
        });
        Ok(())
    }
}

/// No-op [`ProjectEngine`] paired with [`MiniWalk`].
struct MiniProjectEngine;

impl ProjectEngine for MiniProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest,
        _symbols: &mut ryo_language::Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest, _entries: &mut ProjectEntries) {}
}

/// Checks `query::run` over a real temporary disk repository.
fn check_run_over_disk_repo() -> bool {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.mini"), "fn_alpha").expect("write alpha");
    fs::write(dir.path().join("beta.mini"), "fn_beta").expect("write beta");
    let query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let fns = select name, file, span from \"function\";\nemit fns subject \"file\" key(\"span\");",
    )))
    .expect("valid query");
    let mut languages = LanguageRegistrations::<InstrumentsOff>::default();
    let _ordinal = languages.register(
        LanguageName::from(String::from("mini")),
        LanguageBuild::from(String::from("mini-test")),
        NumberedWalk::new(MiniWalk, InstrumentsOff).expect("valid walk"),
        MiniProjectEngine,
    );
    let pool = WorkerPool::current_thread(InstrumentsOff);
    let report = run_query(
        languages,
        &pool,
        MemoryBudget::Unbounded,
        RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::default(),
        },
    )
    .expect("query::run succeeds");
    let cols: Vec<&str> = report.columns.iter().map(AsRef::as_ref).collect();
    cols == vec!["name", "file", "span", "line", "column"]
        && usize::from(report.total) == 2_usize
        && report.rows.len() == 2_usize
}

/// Runs one test scenario.
fn subject(case: RunCase) -> Result<bool, RunCaseError> {
    match case {
        RunCase::SendSyncAndEmptyLint => Ok(check_send_sync_and_empty_lint()),
        RunCase::MeasuredForwarding => Ok(check_measured_forwarding()),
        RunCase::RefusalMapping => Ok(check_refusal_mapping()),
        RunCase::WorkerPoolOverRunsOnCallerScheduler => Ok(check_worker_pool_over()),
        RunCase::RunSucceedsOverDiskRepo => Ok(check_run_over_disk_repo()),
        RunCase::RunRefusesInvalidQuery => {
            let dir = tempfile::tempdir().expect("tempdir");
            let query = RyoQlQuery::try_from(QueryText::from(String::from(
                "let bad = select path from \"no-such-relation\";\nemit bad subject \"path\" key(\"path\");",
            )))
            .expect("non-blank");
            let pool = WorkerPool::current_thread(InstrumentsOff);
            match run_query(
                LanguageRegistrations::default(),
                &pool,
                MemoryBudget::Unbounded,
                RunRequest {
                    root: dir.path().to_path_buf(),
                    queries: vec![query],
                    limit: RowLimit::default(),
                },
            ) {
                Err(RowsError::Query { .. }) => Err(RunCaseError::Query),
                other => panic!("expected RowsError::Query, got {other:?}"),
            }
        }
        RunCase::RunEnforcesTinyMemoryBudget => {
            let dir = tempfile::tempdir().expect("tempdir");
            fs::write(dir.path().join("sample.txt"), "content").expect("write sample");
            let query = RyoQlQuery::try_from(QueryText::from(String::from(
                "let files = select path from \"filesystem.file\";\nemit files subject \"path\" key(\"path\");",
            )))
            .expect("valid query");
            let pool = WorkerPool::current_thread(InstrumentsOff);
            match run_query(
                LanguageRegistrations::default(),
                &pool,
                MemoryBudget::Bytes(MemoryBytes::from(1_u64)),
                RunRequest {
                    root: dir.path().to_path_buf(),
                    queries: vec![query],
                    limit: RowLimit::default(),
                },
            ) {
                Err(RowsError::MemoryBudgetExceeded { .. }) => {
                    Err(RunCaseError::MemoryBudgetExceeded)
                }
                other => panic!("expected RowsError::MemoryBudgetExceeded, got {other:?}"),
            }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
