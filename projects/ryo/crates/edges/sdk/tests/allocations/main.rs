//! DHAT heap-allocation scaling (N vs 4N), zero retained heap leak, and warm-cache allocation
//! proofs across the full composed `ryo::query::Linter` and `ryo::query::validate` SDK edge.

#![cfg(test)]
use dhat::{Alloc, HeapStats, Profiler};
use instrumentation::Off as InstrumentsOff;
use ryo::query::{
    CacheAdapter, CaseSource, ClosedInventory, Corpus, ExecutablePermission, FilePath,
    GivenProjectInventory, LanguageConnection, LanguageName, LanguageRegistrations,
    LintEntryServicePort, Linter, NamedQuery, ProjectAuthorityInputs, ProjectSearchScope,
    ProviderWiring, QueryApplicability, QueryRequest, QueryTextSchema, RepositorySource, RuleId,
    RuleIdSchema, RyoQlQuery, SourceLanguage, SourceText, ValidateRequest, Validator,
    WorkerFactories, WorkerNames, WorkerPool,
};
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FixedNames, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
    SyntaxCompleteness,
};
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, LanguageBuild, ProjectUse,
    Recognition, WalkRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort,
};
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_language::{
    AbsenceCause, CellsServicePort as _, Demand, Dictionary, Element, Expansions, FileColumns,
    FileSummary, Function, FunctionRow, InternServicePort, KindBits, NameText, Offset,
    OptionalCapability, Position, Relation, RowsServicePort as Rows, Symbol, TableFillServicePort,
    TextBytes, TextCarriage, TreeReadServicePort as TreeRead, TreesServicePort, UnknownName,
};
use ryo_relations::catalog::types::Provenance;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::FieldCode;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

/// Per-file state lent to `AllocDemoWalk` fillers.
struct AllocFileState<'f> {
    /// Finished syntax tree.
    tree: &'f FileColumns,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
}

/// Filler writing one `FunctionRow` per `fn_` token.
#[derive(Clone)]
struct AllocFunctionItem<I, Words> {
    /// Measuring kit.
    instruments: I,
    /// Shared dictionary service.
    dictionaries: Words,
}

ryo_language::fills! {
    AllocFunctionItem<I, Words: InternServicePort> => Function, file<'f>(AllocFileState<'f>) |file, words, rows, kit, worker| {
        let summary = FileSummary::from(file.tree);
        let cells = ryo_relations::cells::factory::new(kit.clone());
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let element = Element::from((file.tree, at));
            if element.kind == KindBits::from(2_u16) {
                let span = element.span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(worker.dictionaries.intern(words, TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: cells.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
    }
}

/// Minimal deterministic `WalkProviderServicePort` recognizing `.demo` files for SDK DHAT allocation tests.
#[derive(Clone)]
struct AllocDemoWalk<Words> {
    /// Function relation filler.
    function: AllocFunctionItem<InstrumentsOff, Words>,
}

macro_rules! all_but_alloc_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}

macro_rules! all_but_alloc {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_alloc_entry!($module $row); )* )*
    };
}

impl<Words: InternServicePort<Instruments = InstrumentsOff>> Fillers for AllocDemoWalk<Words> {
    type Instruments = InstrumentsOff;
    fn instruments(&self) -> &Self::Instruments {
        &InstrumentsOff
    }
    type File<'f> = AllocFileState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_alloc);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.function, rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, _file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || ryo_relations::description::factory::new(InstrumentsOff).provenance_of(relation)
                == Provenance::Engine
        {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFillServicePort + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|_, _, out| {
            *out = Bytes::default();
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(2_u16) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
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

/// Borrows the provider, tree writer, scratch and visitor for one file.
struct WalkUseCaseImpl<T>(
    /// Dependencies supplied by the walk factory.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(dependencies: T) -> Self {
        Self(dependencies)
    }
}

impl<Words: InternServicePort<Instruments = InstrumentsOff>> WalkProviderServicePort
    for AllocDemoWalk<Words>
{
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(3_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"alloc-v1")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if Path::new(path.as_ref())
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("demo"))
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

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    Words: InternServicePort<Instruments = InstrumentsOff>,
    Tree: TreeRead,
    V: ParsedVisitServicePort<AllocDemoWalk<Words>>,
> WalkServicePort
    for WalkUseCaseImpl<(
        &AllocDemoWalk<Words>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, _, visit) = &mut self.0;
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(1_u16),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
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
                && token.starts_with(b"fn_")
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
        let finished = tree.finished().as_ref();
        let mut state = AllocFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op `LinkedServicePort` for allocation benchmarks.
struct AllocProject;

impl LinkedServicePort for AllocProject {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Builds a `LanguageRegistrations` bundle with `AllocDemoWalk`.
fn alloc_languages() -> LanguageRegistrations<
    ProviderWiring<
        InstrumentsOff,
        WorkerFactories<
            impl TreesServicePort,
            WorkerNames<
                impl InternServicePort<Instruments = InstrumentsOff>,
                impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            >,
        >,
    >,
    LanguageConnection<impl WalkEngineServicePort + 'static, impl LinkedServicePort + 'static>,
> {
    let (bundle, _ord) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            |_, dictionaries| {
                let words = dictionaries.clone();
                move || AllocDemoWalk {
                    function: AllocFunctionItem {
                        instruments: InstrumentsOff,
                        dictionaries: words.clone(),
                    },
                }
            },
            |_| AllocProject,
        )
        .expect("unique registration");
    bundle
}

/// Heap delta observed across one measured SDK window.
struct HeapDelta {
    /// Total heap bytes allocated during the window.
    bytes: u64,
    /// Total heap blocks allocated during the window.
    blocks: u64,
    /// Live heap bytes before the window.
    before_bytes: usize,
    /// Live heap bytes after the window.
    after_bytes: usize,
    /// Live heap blocks before the window.
    before_blocks: usize,
    /// Live heap blocks after the window.
    after_blocks: usize,
}

/// Function query exercised by the SDK allocation suite.
const FUNC_QUERY: &str =
    "let f = select name, file, span from \"function\";\nemit f subject \"file\" key(\"span\");";

/// Builds one in-memory `QueryRequest` with `rule_count` rules and `file_count` `.demo` files.
fn build_request(rule_prefix: &str, rule_count: usize, file_count: usize) -> QueryRequest {
    let query =
        RyoQlQuery::try_from(QueryTextSchema::from(String::from(FUNC_QUERY))).expect("query");
    let mut rules = BTreeMap::new();
    for rule_idx in 0_usize..rule_count {
        let id = RuleId::try_from(RuleIdSchema::from(format!("{rule_prefix}_{rule_idx:02}")))
            .expect("rule id");
        let _prev = rules.insert(
            id,
            NamedQuery {
                observations: Vec::new(),
                query: query.clone(),
                applicability: QueryApplicability::Always,
                parameters: BTreeMap::new(),
                include: Vec::new(),
                exclude: Vec::new(),
            },
        );
    }
    let sources = (0_usize..file_count)
        .map(|file_idx| CaseSource {
            path: FilePath::from(format!("dir_{rule_prefix}/file_{file_idx:03}.demo")),
            text: SourceText::from(format!("fn_target_{file_idx:03}")),
            executable: ExecutablePermission::PosixNotExecutable,
        })
        .collect();
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from("/repo"),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(sources),
        beside: Vec::new(),
    }
}

/// Measures `linter.lint` heap allocations for one pre-built owned request.
fn measure_owned_lint(
    linter: &Linter<impl LintEntryServicePort>,
    request: QueryRequest,
    expected_rows: usize,
) -> HeapDelta {
    let before = HeapStats::get();
    let mut results = linter.lint(vec![request]);
    let report = results.pop().expect("one answer").expect("lint succeeds");
    assert_eq!(report.rows.len(), expected_rows, "exact expected row count");
    drop(report);
    drop(results);
    let after = HeapStats::get();
    HeapDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

/// Measures net retained heap delta across constructing, linting, and dropping `requests`.
fn measure_retained(
    linter: &Linter<impl LintEntryServicePort>,
    make_requests: impl FnOnce() -> Vec<QueryRequest>,
) -> HeapDelta {
    let before = HeapStats::get();
    for request in make_requests() {
        let mut results = linter.lint(vec![request]);
        let report = results.pop().expect("one answer").expect("lint succeeds");
        assert!(!report.rows.is_empty(), "non-empty rows expected");
        drop(report);
        drop(results);
    }
    let after = HeapStats::get();
    HeapDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

/// At 16 files the SDK used 1,029,447 bytes on Windows and 445,551 on macOS.
/// Both Linux bases used under 1,200 blocks. Bound startup independently of growth.
fn assert_base_budget(base: &HeapDelta) {
    assert!(base.bytes <= 1_200_000, "base used {} bytes", base.bytes);
    assert!(base.blocks <= 2_048, "base used {} blocks", base.blocks);
}

#[test]
fn sdk_linter_allocations_scale_linearly_and_retain_zero_leak() {
    let _profiler = Profiler::builder().testing().build();

    let linter = Linter::new(
        alloc_languages(),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );

    // Warm up SessionCache admissions for all shapes before measuring.
    let _warm_f = measure_owned_lint(
        &linter,
        build_request("files_scale", 1_usize, 1_usize),
        1_usize,
    );
    let _warm_r1 = measure_owned_lint(
        &linter,
        build_request("rules_one", 1_usize, 1_usize),
        1_usize,
    );
    let _warm_r4 = measure_owned_lint(
        &linter,
        build_request("rules_four", 4_usize, 1_usize),
        4_usize,
    );

    // 1. N vs 4N linear file-count scaling (4, 16 and 64 files, 1 rule).
    let base_files = measure_owned_lint(&linter, build_request("files_scale", 1, 4), 4);
    let req_16 = build_request("files_scale", 1_usize, 16_usize);
    let req_64 = build_request("files_scale", 1_usize, 64_usize);
    let small_files = measure_owned_lint(&linter, req_16, 16_usize);
    let quad_files = measure_owned_lint(&linter, req_64, 64_usize);

    assert_base_budget(&base_files);
    // Successive increments (4 to 16, 16 to 64) add four times as many files.
    // Subtracting adjacent readings cancels fixed per-request platform costs.
    for (unit, base, small, quad) in [
        (
            "bytes",
            base_files.bytes,
            small_files.bytes,
            quad_files.bytes,
        ),
        (
            "blocks",
            base_files.blocks,
            small_files.blocks,
            quad_files.blocks,
        ),
    ] {
        assert!(
            base > 0 && small > base && quad > small,
            "expected increasing {unit}: {base}, {small}, {quad}"
        );
        let first = small - base;
        let second = quad - small;
        assert!(
            (2 * first..=9 * first / 2).contains(&second),
            "file-count {unit} increments scaled outside 2x..=4.5x: {base}, {small}, {quad}"
        );
        assert!(
            quad * 2 <= small * 9,
            "total {unit} grew superlinearly: {small}, {quad}"
        );
        #[cfg(target_os = "linux")]
        assert!(
            quad >= small * 2,
            "Linux total {unit} scaled sublinearly: {small}, {quad}"
        );
    }

    // 2. N vs 4N linear rule-count scaling (1 vs 4 rules over 16 files).
    let req_1_rule = build_request("rules_one", 1_usize, 16_usize);
    let req_4_rules = build_request("rules_four", 4_usize, 16_usize);
    let small_rules = measure_owned_lint(&linter, req_1_rule, 16_usize);
    let quad_rules = measure_owned_lint(&linter, req_4_rules, 64_usize);

    assert!(
        quad_rules.bytes > small_rules.bytes,
        "4 rules must allocate more bytes than 1 rule: 1={}, 4={}",
        small_rules.bytes,
        quad_rules.bytes
    );
    assert!(
        quad_rules.bytes * 2_u64 <= small_rules.bytes * 9_u64,
        "rule-count bytes grew superlinearly: 1={}, 4={}",
        small_rules.bytes,
        quad_rules.bytes
    );
    assert!(
        quad_rules.blocks * 2_u64 <= small_rules.blocks * 9_u64,
        "rule-count blocks grew superlinearly: 1={}, 4={}",
        small_rules.blocks,
        quad_rules.blocks
    );

    // 3. Exact zero-leak proof across 8 warmed `Linter::lint` rounds.
    let zero_leak = measure_retained(&linter, || {
        std::iter::repeat_with(|| build_request("files_scale", 1_usize, 8_usize))
            .take(8_usize)
            .collect()
    });
    assert_eq!(
        zero_leak.after_bytes, zero_leak.before_bytes,
        "warmed SDK Linter::lint must retain zero live heap bytes"
    );
    assert_eq!(
        zero_leak.after_blocks, zero_leak.before_blocks,
        "warmed SDK Linter::lint must retain zero live heap blocks"
    );

    assert_warm_memory_and_validate_zero_leak();
}

/// Proves warm `CacheAdapter::memory()` replays allocate less than cold scans and retain zero extra heap,
/// and repeated `query::validate` calls retain zero heap.
fn assert_warm_memory_and_validate_zero_leak() {
    // 4. Warm `CacheAdapter::memory()` replay allocates less than cold scan and retains zero extra heap.
    let mem_linter = Linter::new(
        alloc_languages(),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::memory(),
    );
    let cold_mem = measure_owned_lint(
        &mem_linter,
        build_request("warm_mem", 1_usize, 16_usize),
        16_usize,
    );
    let warm_mem = measure_owned_lint(
        &mem_linter,
        build_request("warm_mem", 1_usize, 16_usize),
        16_usize,
    );
    assert!(
        warm_mem.bytes < cold_mem.bytes,
        "warm memory cache hit must allocate fewer bytes than cold scan: cold={}, warm={}",
        cold_mem.bytes,
        warm_mem.bytes
    );
    let warm_zero_leak = measure_retained(&mem_linter, || {
        std::iter::repeat_with(|| build_request("warm_mem", 1_usize, 16_usize))
            .take(4_usize)
            .collect()
    });
    assert_eq!(
        warm_zero_leak.after_bytes, warm_zero_leak.before_bytes,
        "warm memory cache replays must retain zero extra live heap bytes"
    );
    assert_eq!(
        warm_zero_leak.after_blocks, warm_zero_leak.before_blocks,
        "warm memory cache replays must retain zero extra live heap blocks"
    );

    // 5. Zero-leak proof across repeated `Validator::validate` calls.
    let validator = Validator::new(alloc_languages());
    let query =
        RyoQlQuery::try_from(QueryTextSchema::from(String::from(FUNC_QUERY))).expect("query");
    let _warm_val = validator
        .validate(ValidateRequest {
            text: query.clone(),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("warm validate");
    let before_val = HeapStats::get();
    for _ in 0_usize..8_usize {
        let rep = validator
            .validate(ValidateRequest {
                text: query.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: Vec::new(),
            })
            .expect("validate succeeds");
        assert!(
            u64::from(rep.steps) >= 1_u64,
            "validated query must report at least one step"
        );
        drop(rep);
    }
    let after_val = HeapStats::get();
    assert_eq!(
        after_val.curr_bytes, before_val.curr_bytes,
        "repeated query::validate must retain zero live heap bytes"
    );
    assert_eq!(
        after_val.curr_blocks, before_val.curr_blocks,
        "repeated query::validate must retain zero live heap blocks"
    );
}
