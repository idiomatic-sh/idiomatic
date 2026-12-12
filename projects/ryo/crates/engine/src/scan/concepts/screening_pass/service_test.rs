//! Unit tests for `ScreeningPassService`, lend completeness, projections, and lazy checks views.

use super::interface::ScreeningPass as _;
use super::service::{
    ScreeningPassEnv, ScreeningPassService, lend_completeness, refresh_file_fields,
    with_checks_view_for_test,
};
use super::types::{FieldVocabulary, FileLend, GroupViewInputs, LentWalk};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords, RowKeeping};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::crossing_origins::types::{
    FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::concepts::file_visit::service::FileVisitService;
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup, ScanScratch};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, InputReadFailure, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{
    Facts, ParseRecovery, ProjectionCoverage, ScreenRequirements, ScreenScratch, ScreenTarget,
    Screens, Verdict,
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
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{
    Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, InputSource, Programs,
    RuleReads,
};
use ryo_relations::{Catalog as _, CatalogService, FileId, LanguageName, Relation, TermsService};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowCount, Shape, StoreFactory as _, StoredRead as _,
    TableFill, WorkerShare,
};
use ryo_tree::{FileTree, LocateService};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestHost;
impl HostTables for TestHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct TestProject;
impl ProjectTables for TestProject {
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
impl Bind for StubBind {
    fn bind(
        &self,
        _programs: &Programs,
        request: BindRequest<'_>,
        _words: &mut impl Intern,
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
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}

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
        _words: &mut impl Intern,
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

struct TestPassEnv;
impl ScreeningPassEnv for TestPassEnv {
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
    fn fills_are_complete(&mut self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(&mut self, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

#[test]
fn not_lent_produces_complete_lend_state_and_empty_projections() {
    let mut lend = FileLend::<NoFactSource>::NotLent;
    let state = lend_completeness(&mut lend);
    assert_eq!(state.parse, ParseRecovery::Whole);
    assert_eq!(state.completeness.kinds, ProjectionCoverage::Complete);
    assert_eq!(state.fills_complete, FillCompleteness::Complete);

    let pass = ScreeningPassService::<TestPassEnv>::new(
        RecordingScreen {
            contents_calls: AtomicUsize::new(0_usize),
            checks_calls: AtomicUsize::new(0_usize),
        },
        SymbolTableService,
        Off,
    );
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut words = Vec::new();
    pass.project_position_words(&lend, FileBytes::from(&b"abc"[..]), &mut dict, &mut words);
    assert_eq!(words.len(), 0_usize);

    let mut fields = WordSlice::default();
    refresh_file_fields(&lend, FieldVocabulary::PerFile, &mut dict, &mut fields);
    assert_eq!(fields.as_slice(), []);
}

fn make_lazy_check_group_and_worker(
    rel: Relation,
    factory: &Store,
) -> (PreparedGroup, GroupWorkerState<Store>) {
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let group = PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        asked_first_index: crate::scan::concepts::file_visit::types::AskedFirstIndex::default(),
        release_schedule: crate::scan::concepts::file_visit::types::ReleaseSchedule::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    };
    let worker_group = GroupWorkerState::<Store> {
        buffers: ryo_operators::run::service::open(factory, WorkerShare(Count::from(1_usize))),
        dictionary: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(
            Count::from(CatalogService.all().len()),
            FillCompleteness::Complete,
        ),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: ryo_table::table::service::reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: ryo_tree::Presence::Absent,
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
    let tree = FileTree::default();
    let empty_tree = FileTree::default();
    let mut facts = LazyCheckFacts { fills: 0_usize };
    let (mut fact_words, mut named_words) = (
        ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
    );
    let (notes, fields, mut symbols) = (
        Bytes::default(),
        ryo_language::FieldNames(Vec::new()),
        Symbols::default(),
    );
    let mut num_file = NumberedFile {
        tree: &tree,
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
    let lend_state = lend_completeness(&mut lend);
    let view_inputs = GroupViewInputs {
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
    };
    let lang = LanguageName::from("test".to_owned());
    let lazy_rows = with_checks_view_for_test(
        &view_inputs,
        &lang,
        &empty_tree,
        &mut lend,
        &mut worker_group,
        &[],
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
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let programs = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::new(),
    );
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
        Store::default(),
        StubBind,
        RecordingScreen {
            contents_calls: AtomicUsize::new(0_usize),
            checks_calls: AtomicUsize::new(0_usize),
        },
        LocateService::new(Off),
        CatalogService,
        TermsService,
        Off,
    );
    let frozen = visit.share(inputs);
    let core = visit.open_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let open_counters = core.open_counters;
    let mut scratch: ScanScratch<'_, _, _, TestHost> =
        ScanScratch::from_parts(Some(core), open_counters, Vec::new(), ());
    let screen = RecordingScreen {
        contents_calls: AtomicUsize::new(0_usize),
        checks_calls: AtomicUsize::new(0_usize),
    };
    let pass = ScreeningPassService::<TestPassEnv>::new(screen, SymbolTableService, Off);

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
    assert_eq!(screened.rules().len(), 1_usize);
    assert_eq!(screened.rules()[0].verdict, Verdict::Skip);

    let failed = InputReadFailure::from("unreadable".to_owned());
    let fail_file = ScanFile {
        read: FileRead::Unreadable(&failed),
        ..ok_file
    };
    let screened_fail = pass.pass::<_, NoFactSource>(&fail_file, FileLend::NotLent, &mut scratch);
    // Failed read bypasses contents exclusion, so verdict stays Run.
    assert_eq!(screened_fail.rules()[0].verdict, Verdict::Run);
}
