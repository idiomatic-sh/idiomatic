//! Unit tests for `ScreeningPassService`, lend completeness, projections, and lazy checks views.

use super::interface::ScreeningPass as _;
use super::service::{ScreeningPassEnv, ScreeningPassService};
use super::types::{
    FieldVocabulary, FileLend, GroupViewInputs, LazyScreenHandles, LentWalk, WordProjectionMode,
};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords, RowKeeping};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::crossing_origins::types::{
    FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, LentProvider, RunWordsView, WordSlice,
};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::concepts::file_visit::service::FileVisitService;
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup, ScanScratch};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::concepts::word_projection::service::lend_completeness;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, InputReadFailure, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{ScreenFile, ScreenServicePort as Screen};
use crate::screen::types::{
    Facts, ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FactSource, FileCompleteness, FilePath, FileProject,
    FileRows, FillCompleteness, FillExtent, LanguageNaming, NamedRequest, NoteRequest,
    NumberedFile, ObservedEntries, ObservedEntryState, ProjectSearchScope, RenderOutcome,
    RenderRequest, RootPath, SourcePath, SymbolTableService, Symbols, SyntaxCompleteness,
    WalkError,
};
use ryo_operators::{HostedNumber, PreparedProgram, RuleOrdinal};
use ryo_plan::{
    lower::types::{BindingNumber, BindingSlice},
    partition::types::RuleCut,
};
use ryo_programs::{
    BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, InputSource, Programs, RuleReads,
    bind::interface::BindServicePort,
};
use ryo_relations::{
    CatalogService, TermsService, catalog::interface::Catalog as _, catalog::types::Relation,
    cells::types::FileId, description::types::LanguageName,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;

use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, Count, RowCount},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    tables::{interface::TablesServicePort as _, types::WorkerShare},
};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestHost;
impl HostTables for TestHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = crate::HostValue<'_>>>,
        FileRefusal,
    > {
        Ok(std::iter::empty::<std::iter::Empty<crate::HostValue<'_>>>())
    }
}

struct TestProject;
impl<K: instrumentation::Instruments> ProjectTables<K> for TestProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        _output: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        Ok(ProjectFileRead::default())
    }
}

struct DummyObserve(ProjectSearchScope);
impl FileProject for DummyObserve {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

struct StubBind;
impl BindServicePort for StubBind {
    fn bind(
        &self,
        _programs: &Programs,
        request: BindRequest<'_>,
        _words: &mut Dictionary,
    ) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|entry| BindEntry {
                rule: entry.rule,
                binding: entry.binding,
                result: Ok(BoundRule {
                    emit: BoundEmit {
                        node: 0_u32.into(),
                        subject: ColumnNumber::from(0_u32),
                        key: Box::new([]),
                    },
                    cut: RuleCut::FileLocal,
                    reads: RuleReads {
                        filled: Box::new([]),
                        declared: Box::new([]),
                        tree: Box::new([]),
                        hosted: Box::new([]),
                    },
                    crossings: Box::new([]),
                }),
            })
            .collect();
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}

#[derive(Default)]
struct RecordingScreen {
    contents_calls: AtomicUsize,
    checks_calls: AtomicUsize,
}

impl Screen for RecordingScreen {
    fn prepare_screens(
        &self,
        _programs: &Programs,
        _requirements: &ScreenRequirements,
        _bound: &BoundPrograms,
        _admitted: &[RuleOrdinal],
        _target: ScreenTarget<'_>,
        _words: &mut Dictionary,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let _prev = self.contents_calls.fetch_add(1_usize, Ordering::Relaxed);
        for verdict in verdicts {
            *verdict = Verdict::Skip;
        }
    }
    fn checks<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let _prev = self.checks_calls.fetch_add(1_usize, Ordering::Relaxed);
    }
}

struct TestPassEnv<D, A, T>(std::marker::PhantomData<(D, A, T)>);
impl<
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    A: ryo_table::table::interface::TableServicePort,
    T: ryo_tree::trees::interface::TreesServicePort,
> ScreeningPassEnv for TestPassEnv<D, A, T>
{
    type Table = A;
    type Trees = T;
    type Dictionaries = D;
    type Screen = RecordingScreen;
    type Symbols = SymbolTableService;
    type Instruments = Off;
}

struct LazyCheckFacts {
    fills: usize,
}

impl FactSource for LazyCheckFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        relation: Relation,
        _: &Demand,
        _: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.fills += 1_usize;
        for _ in CatalogService.kinds(relation) {
            let mut col = out.take();
            col.push(CellWord::from(0_u64));
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Whole)
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(
        &mut self,
        _: &ryo_tree::tree_read::types::FileColumns,
        _: ByteSlice<'_>,
        _: &mut Bytes,
    ) {
    }
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

fn make_lazy_check_group_and_worker(
    rel: Relation,
    factory: &Store,
) -> (PreparedGroup, GroupWorkerState<Store>) {
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let group = PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: crate::scan::concepts::file_visit::types::UpfrontRelationIndex::default(),
        release_schedule: crate::scan::concepts::file_visit::types::ReleaseSchedule::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    };
    let worker_group = GroupWorkerState::<Store> {
        buffers: ryo_operators::FileBuffers::from(
            factory.worker(WorkerShare(Count::from(1_usize))),
        ),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(Count::from(CatalogService.all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: ryo_tree::tree_read::types::Presence::Absent,
    };
    (group, worker_group)
}

#[test]
fn with_checks_view_enables_lazy_catalog_fill_during_screen_checks() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| CatalogService.kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let factory = Store::default();
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let (group, mut worker_group) = make_lazy_check_group_and_worker(rel, &factory);
    let hosted = BTreeMap::new();
    let tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let empty_tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let mut facts = LazyCheckFacts { fills: 0_usize };
    let (mut fact_words, mut named_words) = (
        ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
    );
    let (notes, fields, mut symbols) = (
        Bytes::default(),
        ryo_language::FieldNames(Vec::new()),
        Symbols::default(),
    );
    let mut num_file = NumberedFile {
        tree: tree.as_ref(),
        words: &[],
        fields: &fields,
        completeness: FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },
        facts: &mut facts,
        fact_words: &mut fact_words,
        named_words: &mut named_words,
        notes: &notes,
    };
    let mut lend = FileLend::Lent(LentWalk::from_numbered(&mut num_file, &mut symbols));
    let lend_state = lend_completeness(&lend);
    let lang = LanguageName::from("test".to_owned());
    let view_inputs = GroupViewInputs {
        language_name: &lang,
        file_id: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b"abc"[..]),
        lend_state,
        position_words: None,
        group: &group,
        catalog: &snapshot,
        field_words: &[],
        vocab: FieldVocabulary::Fixed,
        reader_store: &reader_store,
        hosted: &hosted,
        file_language: FileLanguage::Claimed(ryo_language::LanguageNumber::from(0_u32)),
    };
    let pass = ScreeningPassService::<TestPassEnv<_, _, _>>::new(
        RecordingScreen::default(),
        SymbolTableService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        &crate::scan::service_test::fake_store::trees(Off),
        Off,
    );
    let lazy_rows = with_checks_view_for_test(
        &pass,
        &view_inputs,
        &lang,
        empty_tree.as_ref(),
        &mut lend,
        &mut worker_group,
        |view, _| match view.facts(rel) {
            Facts::Rows(reader) => reader.rows(),
            Facts::Unknown => panic!("expected lazy fill rows in checks screen view"),
        },
    );
    assert_eq!(lazy_rows, RowCount::from(1_usize));
    assert_eq!(facts.fills, 1_usize);
    worker_group
        .fact_cache
        .release_all(&mut worker_group.buffers);
}

#[test]
fn screening_pass_runs_contents_and_checks_and_bypasses_contents_on_failed_read() {
    let programs = empty_programs();
    let reqs = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let hosts: [TestHost; 0] = [];
    let inputs = ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    };
    let visit = FileVisitService::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: StubBind,
            prepare_screens: RecordingScreen::default(),
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        Off,
    );
    let frozen = visit.share(inputs);
    let core = visit.open_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let open_counters = core.open_counters;
    let mut scratch: ScanScratch<'_, _, _, TestHost, (), Off> =
        ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let screen = RecordingScreen::default();
    let pass = ScreeningPassService::<TestPassEnv<_, _, _>>::new(
        screen,
        SymbolTableService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        &crate::scan::service_test::fake_store::trees(Off),
        Off,
    );

    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [TestProject; 0] = [];

    let ok_file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"hello"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &enabled,
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let screened = pass.pass::<_, NoFactSource>(&ok_file, FileLend::NotLent, &mut scratch);
    assert_eq!(screened.as_ref().len(), 1_usize);
    assert_eq!(screened.as_ref()[0].verdict, Verdict::Skip);

    let failed = InputReadFailure::from("unreadable".to_owned());
    let fail_file = ScanFile {
        read: FileRead::Unreadable(&failed),
        ..ok_file
    };
    let screened_fail = pass.pass::<_, NoFactSource>(&fail_file, FileLend::NotLent, &mut scratch);
    // Failed read bypasses contents exclusion, so verdict stays Run.
    assert_eq!(screened_fail.as_ref()[0].verdict, Verdict::Run);
}

/// Test-only helper invoking `visit` with a checks-phase `FileInputs` view (wiring lazy fills when lent).
fn with_checks_view_for_test<S, F, R, D, A, T>(
    pass: &ScreeningPassService<TestPassEnv<D, A, T>>,
    view_inputs: &GroupViewInputs<'_, S>,
    language_name: &LanguageName,
    empty_tree: &ryo_tree::tree_read::types::FileColumns,
    lend: &mut FileLend<'_, '_, F>,
    worker_group: &mut GroupWorkerState<S>,
    visit: impl FnOnce(&FileInputs<'_, '_, S, F, D, A, T::Lookup>, &mut ScreenScratch) -> R,
) -> R
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
    F: FactAccess,
    A: ryo_table::table::interface::TableServicePort,
    T: ryo_tree::trees::interface::TreesServicePort,
{
    use std::cell::RefCell;

    match lend {
        FileLend::Lent(num_file) => {
            let bounds = ExtentBounds {
                home: view_inputs.file_id,
                elements: Count::from(usize::from(
                    ryo_tree::tree_read::types::FileSummary::from(num_file.tree).elements,
                )),
                bytes: Count::from(<&[u8]>::from(view_inputs.source).len()),
            };
            let facts_cell = RefCell::new(&mut *num_file.facts);
            let file_words_cell = RefCell::new(&mut *num_file.fact_words);
            let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
            let buffers_cell = RefCell::new(&mut worker_group.buffers);
            let run_words_cell = RefCell::new(&mut worker_group.dictionary);
            let lazy = LazyScreenHandles {
                provider: LentProvider {
                    facts: &facts_cell,
                    file_words: &file_words_cell,
                    language: language_name,
                    bounds,
                    reserved: &worker_group.reserved,
                    word_cache: &word_cache_cell,
                },
                buffers: &buffers_cell,
            };
            let view = pass.make_screen_view::<S, F>(
                view_inputs,
                num_file.tree,
                &worker_group.fact_cache,
                RunWordsView::Lazy(&run_words_cell),
                Some(lazy),
            );
            let out = visit(&view, &mut worker_group.screen_scratch);
            worker_group.file_word_cache = word_cache_cell.into_inner();
            out
        }
        FileLend::NotLent => {
            let view = pass.make_screen_view::<S, F>(
                view_inputs,
                empty_tree,
                &worker_group.fact_cache,
                RunWordsView::Borrowed(&worker_group.dictionary),
                None,
            );
            visit(&view, &mut worker_group.screen_scratch)
        }
    }
}

fn run_word_projection(
    tokens: &[Option<&str>],
    mode: WordProjectionMode,
    dict: &mut Dictionary,
) -> (
    crate::screen::types::NonAsciiBareWord,
    Vec<ryo_symbols::lookup::types::TextId>,
) {
    use ryo_language::{FieldNames, NameText, Symbol, SymbolTable as _};

    let pass = ScreeningPassService::<TestPassEnv<_, _, _>>::new(
        RecordingScreen::default(),
        SymbolTableService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        &crate::scan::service_test::fake_store::trees(Off),
        Off,
    );
    let source = b"";
    let mut syms = Symbols::default();
    let word_syms: Vec<_> = tokens
        .iter()
        .map(|entry| match entry {
            Some(text) => SymbolTableService.intern_derived(
                &mut syms,
                ByteSlice::from(source.as_slice()),
                NameText::from(*text),
            ),
            None => Symbol::NO_SYMBOL,
        })
        .collect();
    let tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let mut fact_words = fresh_words();
    let mut named_words = fresh_words();
    let fields = FieldNames(Vec::new());
    let notes = Bytes::default();
    let mut facts = NoFactSource;
    let mut cache = Vec::new();
    let mut out = Vec::new();
    let lend = FileLend::Lent(LentWalk {
        tree: tree.as_ref(),
        words: &word_syms,
        fact_words: &mut fact_words,
        named_words: &mut named_words,
        fields: &fields,
        completeness: FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },
        notes: &notes,
        facts: &mut facts,
        symbols: &mut syms,
    });
    let flag = pass.project_position_words(
        &lend,
        FileBytes::from(source.as_slice()),
        dict,
        mode,
        &mut cache,
        &mut out,
    );
    (flag, out)
}

#[test]
fn project_position_words_find_only_avoids_interning_and_flags_non_ascii_bare_words() {
    use crate::screen::types::NonAsciiBareWord;
    use ryo_symbols::lookup::{interface::LookupServicePort as _, types::TextId};

    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dict = fresh_words();
    let _absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    let known = dictionaries.intern(&mut dict, TextBytes::from(&b"eval"[..]));
    let count_before = dictionaries.count(&dict);

    let (flag, out) = run_word_projection(
        &[
            None,
            Some("eval"),
            Some("unseen"),
            Some("eval"),
            Some("# \u{00e9}tude"),
            Some("\"\u{00e9}tude\""),
        ],
        WordProjectionMode::FindOnly,
        &mut dict,
    );
    assert_eq!(
        flag,
        NonAsciiBareWord::Absent,
        "UTF-8 comments and quoted strings must not trigger NonAsciiBareWord"
    );
    assert_eq!(
        dictionaries.count(&dict),
        count_before,
        "FindOnly mode must never intern unseen tokens into Dictionary"
    );
    assert_eq!(
        out,
        vec![
            TextId::from(0_u32),
            known,
            TextId::from(0_u32),
            known,
            TextId::from(0_u32),
            TextId::from(0_u32),
        ]
    );

    let (flag_nfkc, _) = run_word_projection(
        &[Some("\u{ff45}\u{ff56}\u{ff41}\u{ff4c}")],
        WordProjectionMode::FindOnly,
        &mut dict,
    );
    assert_eq!(
        flag_nfkc,
        NonAsciiBareWord::Present,
        "bare non-ASCII NFKC identifier must raise NonAsciiBareWord"
    );

    let (flag_escaped, _) = run_word_projection(
        &[Some("\\u0066oo")],
        WordProjectionMode::FindOnly,
        &mut dict,
    );
    assert_eq!(
        flag_escaped,
        NonAsciiBareWord::Present,
        "backslash-escaped identifier must raise NonAsciiBareWord"
    );

    let (flag_mixed, _) = run_word_projection(
        &[Some("\u{00e4}\\u0062")],
        WordProjectionMode::FindOnly,
        &mut dict,
    );
    assert_eq!(
        flag_mixed,
        NonAsciiBareWord::Present,
        "non-ASCII-prefixed backslash-escaped identifier must raise NonAsciiBareWord"
    );

    drop(run_word_projection(
        &[Some("\\u0066oo")],
        WordProjectionMode::Intern,
        &mut dict,
    ));
    assert!(
        dictionaries.count(&dict) > count_before,
        "Intern mode must intern unseen tokens for pattern predicates"
    );
}

fn fresh_words() -> Dictionary {
    ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default())
}

fn empty_programs() -> Programs {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dict = dictionaries.layer(&FrozenDictionary::default());
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    ryo_programs::programs(dictionaries.freeze(dict), absent, Vec::new(), Vec::new())
}
