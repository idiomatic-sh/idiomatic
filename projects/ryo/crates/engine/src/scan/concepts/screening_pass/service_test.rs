//! Unit tests for `ScreeningPassService`, lend completeness, projections, and lazy checks views.
use super::interface::{ScreenedFileServicePort as _, ScreeningPassServicePort};
use super::service;
use super::types::{
    FieldVocabulary, FileLend, GroupViewInputs, LentWalk, ScreenedFile, ScreenedFileInputs,
    ScreenedRule, WordProjectionMode, WordProjectionRequest,
};
use crate::answers::types::{AbsentWord, AnswerWordsIndex, RowKeeping};
use crate::file_visit::interface::{
    FilePreparationServicePort as _, FileVisitServicePort, LanguageGroupsServicePort as _,
};
use crate::file_visit::types::{
    FileDemand, FilePreparation, GroupPreparation, GroupWorkerState, PreparedGroup,
    ReleaseSchedule, ScanScratch, ScanScratchCore, UpfrontRelationIndex, VocabularyResources,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::project_tables::interface::{FileTablesServicePort, WitnessServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::project_tables::types::ProjectFileRead;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::fact_access::service_test::RefusingFile;
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, LentProvider, ProviderLoan, RunWordsView, WordSlice,
};
use crate::scan::concepts::file_relations::types::{ExtentBounds, WordTranslationCache};
use crate::scan::concepts::{
    catalog_snapshot, crossing_origins, file_inputs, file_relations, upfront_fill, word_projection,
};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::{self, fake_store};
use crate::scan::types::BindingPlace;
use crate::scan::types::LanguageWalkSnapshot;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, InputReadFailure, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{
    ScreenCleanupServicePort, ScreenFileServicePort, ScreenPreparationServicePort,
    ScreenServicePort as Screen, ScreenSessionServicePort,
};
use crate::screen::types::{
    Facts, NonAsciiBareWord, ParseRecovery, PositionWords, ProjectionCoverage, ScreenRequirements,
    ScreenScratch, ScreenTarget, Screens, Verdict,
};
use fake_store::Store;
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Demand;
use ryo_language::NameText;
use ryo_language::RenderOutcome;
use ryo_language::RenderRequest;
use ryo_language::Symbol;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, NamedFillServicePort,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::NoteRequest;
use ryo_operators::run::interface::RunServicePort;
use ryo_programs::bind::types::BoundParts;
use ryo_programs::load::types::ProgramParts;
use ryo_symbols::lookup::types::TextCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::errors::WalkError;

use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::InputSource;
use ryo_programs::bind::types::RuleReads;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;

use crate::screen::types::PositionWordBuffer;
use ryo_language::connection::concepts::facts::types::NamedFillOutcomes;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence};
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::sync::atomic::{AtomicUsize, Ordering};

struct TestHost;
impl HostTablesServicePort for TestHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}

struct TestProject;
impl<K: Instruments> ProjectTablesServicePort<K> for TestProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }

    type Witness<'a, T>
        = Witness<'a, T>
    where
        T: TableFill + 'a;
    type File<'a, O, W>
        = Output
    where
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<'a, T> From<(&'a TestProject, &'a mut T)> for Witness<'a, T> {
    fn from((_, output): (&'a TestProject, &'a mut T)) -> Self {
        Self(output)
    }
}
impl<T: TableFill> WitnessServicePort for Witness<'_, T> {
    fn witness(
        self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
    ) -> WitnessAvailability {
        let Witness(_output) = self;
        WitnessAvailability::Unavailable
    }
}
impl<'a, O, W> From<(&'a TestProject, (&'a O, &'a mut [W]))> for Output {
    fn from(_: (&'a TestProject, (&'a O, &'a mut [W]))) -> Self {
        Self
    }
}
impl FileTablesServicePort for Output {
    fn file_tables(self, _request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        Ok(ProjectFileRead::default())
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
        bound_programs(
            PreparedProgram::default(),
            StepNodes::from(BTreeMap::new()),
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
    type Recorder = Off;
    fn instruments(&self) -> &Off {
        &Off
    }
    type Preparation<'a, W>
        = RecordingReader<'a>
    where
        W: SourceWordsServicePort + 'a;
    type Session<'a, F>
        = RecordingReader<'a>
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = RecordingReader<'a>;
}
struct RecordingReader<'a>(&'a RecordingScreen);
impl<'a, W> From<(&'a RecordingScreen, &'a W)> for RecordingReader<'a> {
    fn from((screen, _): (&'a RecordingScreen, &'a W)) -> Self {
        Self(screen)
    }
}
impl ScreenPreparationServicePort for RecordingReader<'_> {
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
}
impl<'a, F> From<(&'a RecordingScreen, &'a F, &'a mut ScreenScratch)> for RecordingReader<'a> {
    fn from((screen, _, _): (&'a RecordingScreen, &'a F, &'a mut ScreenScratch)) -> Self {
        Self(screen)
    }
}
impl<'a> From<(&'a RecordingScreen, &'a mut ScreenScratch)> for RecordingReader<'a> {
    fn from((screen, _): (&'a RecordingScreen, &'a mut ScreenScratch)) -> Self {
        Self(screen)
    }
}
impl ScreenCleanupServicePort for RecordingReader<'_> {
    fn clear_ephemeral_words(&mut self, _: TextCount) {}
    fn end_file_and_shrink(&mut self) {}
}
impl ScreenSessionServicePort for RecordingReader<'_> {
    fn contents(&mut self, _: &Screens, _: &[BindingNumber], verdicts: &mut [Verdict]) {
        let _prev = self.0.contents_calls.fetch_add(1_usize, Ordering::Relaxed);
        verdicts.fill(Verdict::Skip);
    }
    fn checks(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {
        let _prev = self.0.checks_calls.fetch_add(1_usize, Ordering::Relaxed);
    }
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

    type Fill<'a, T>
        = LazyWriter<'a, &'a mut T>
    where
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = LazyWriter<'a, &'a mut [&'b mut T]>
    where
        'b: 'a,
        T: TableFill + 'b;
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _: &FileColumns, _: ByteSlice<'_>, _: &mut Bytes) {}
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
) -> (
    PreparedGroup,
    GroupWorkerState<Store, impl RunServicePort<Store>>,
) {
    let bound = bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let group = PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: ReleaseSchedule::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    };
    let worker_group = GroupWorkerState::<Store, _> {
        buffers: Box::new(service_test::worker(
            factory.worker(WorkerShare(Count::from(1_usize))),
        )),
        dictionary: service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::from(Count::from(service_test::catalog(Off).all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWordsIndex::default(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: Presence::Absent,
    };
    (group, worker_group)
}

#[test]
fn with_checks_view_enables_lazy_catalog_fill_during_screen_checks() {
    let snapshot = catalog_snapshot::service_test::snapshot();
    let rel = *service_test::catalog(Off)
        .all()
        .iter()
        .find(|&&rel| service_test::catalog(Off).kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let factory = Store::default();
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let (group, mut worker_group) = make_lazy_check_group_and_worker(rel, &factory);
    let hosted = BTreeMap::new();
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let mut facts = LazyCheckFacts { fills: 0_usize };
    let (mut fact_words, mut named_words) = (
        service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
        service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
    );
    let (notes, fields, mut symbols) =
        (Bytes::default(), FieldNames(Vec::new()), Symbols::default());
    let num_file = NumberedFile {
        source: ByteSlice::default(),
        tree: tree.as_ref(),
        words: &[],
        fields: &fields,
        completeness: FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },

        fact_words: &mut fact_words,
        named_words: &mut named_words,
        notes: &notes,
    };
    let mut lend = FileLend::Lent(LentWalk {
        source: num_file.source,
        tree: num_file.tree,
        words: num_file.words,
        fact_words: num_file.fact_words,
        named_words: num_file.named_words,
        fields: num_file.fields,
        completeness: num_file.completeness,
        notes: num_file.notes,
        facts: &mut facts,
        symbols: &mut symbols,
    });
    let lend_state = service::lend_completeness(match &lend {
        FileLend::Lent(walk) => Some(walk.completeness),
        FileLend::NotLent => None,
    });
    let lang = LanguageName::from("test".to_owned());
    let view_inputs = GroupViewInputs {
        language_name: &lang,
        file_id: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b"abc"[..]),
        lend_state,
        position_words: PositionWords::NotProjected,
        group: &group,
        catalog: &snapshot,
        field_words: &[],
        vocab: FieldVocabulary::Fixed,
        hosted: &hosted,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let lazy_rows = lazy_rows(
        &words(),
        &reader_store,
        &view_inputs,
        &lang,
        &mut lend,
        &mut worker_group,
        rel,
    );
    assert_eq!(lazy_rows, RowCount::from(1_usize));
    assert_eq!(facts.fills, 1_usize);
    release(&words(), &mut worker_group);
}

#[test]
fn screening_pass_runs_contents_and_checks_and_bypasses_contents_on_failed_read() {
    let service = subject();

    check(&service);
}
fn check<T>(service: &T)
where
    T: ScreeningPassServicePort<Off>,
{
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
    };
    let visit = file_visit();
    let shared = service_test::prepare_visit(&visit, &hosts).share_with_hosts(inputs);
    let mut core = visit.open_core_with_hosts(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    open_language_groups(&visit, &mut core, FileLanguage::Unclaimed);
    let open_counters = core.open_counters;
    let mut scratch: ScanScratch<'_, _, _, (), Off, _> =
        ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];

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

        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    assert_eq!(
        T::File::from((
            service,
            &ok_file,
            &projects[..],
            FileLend::<RefusingFile>::NotLent,
            &mut scratch
        ))
        .pass(&FileDemand::default()),
        ScreenedFile::from(vec![ScreenedRule {
            binding: places[0],
            verdict: Verdict::Skip
        }])
    );

    let failed = InputReadFailure::from("unreadable".to_owned());
    let fail_file = ScanFile {
        read: FileRead::Unreadable(&failed),
        ..ok_file
    };
    assert_eq!(
        T::File::from((
            service,
            &fail_file,
            &projects[..],
            FileLend::<RefusingFile>::NotLent,
            &mut scratch
        ))
        .pass(&FileDemand::default()),
        ScreenedFile::from(vec![ScreenedRule {
            binding: places[0],
            verdict: Verdict::Run
        }])
    );
}

fn lazy_rows<W, F, S>(
    policy: &W,
    reader_store: &S,
    view_inputs: &GroupViewInputs<'_, S::Table>,
    language_name: &LanguageName,
    lend: &mut FileLend<'_, '_, F>,
    worker_group: &mut GroupWorkerState<S, impl RunServicePort<S>>,
    rel: Relation,
) -> RowCount
where
    W: FileInputsServicePort,
    F: FactAccess,
    S: WorkerTablesServicePort,
{
    let FileLend::Lent(num_file) = lend else {
        panic!("Expected a file")
    };
    let bounds = ExtentBounds {
        home: view_inputs.file_id,
        elements: Count::from(usize::from(FileSummary::from(num_file.tree).elements)),
        bytes: Count::from(<&[u8]>::from(view_inputs.source).len()),
    };
    let provider = ProviderLoan::Lent(LentProvider {
        facts: num_file.facts,
        file_words: num_file.fact_words,
        language: language_name,
        bounds,
        reserved: &worker_group.reserved,
        word_cache: &mut worker_group.file_word_cache,
    });
    let view = W::Screen::from((
        policy,
        reader_store,
        worker_group.buffers.writes(),
        ScreenedFileInputs::from((view_inputs, num_file.tree)).0,
        &mut worker_group.fact_cache,
        RunWordsView::Mutable(&mut worker_group.dictionary),
        provider,
    ));
    let rows = match view.facts(rel) {
        Facts::Rows(reader) => reader.rows(),
        Facts::Unknown => panic!("expected lazy fill rows in checks screen view"),
    };
    drop(view);
    rows
}
fn run_word_projection(
    tokens: &[Option<&str>],
    mode: WordProjectionMode,
    dict: &mut Dictionary,
) -> (NonAsciiBareWord, Vec<TextId>) {
    let pass = subject();
    let source = b"";
    let mut syms = Symbols::default();
    let word_syms: Vec<_> = tokens
        .iter()
        .map(|entry| match entry {
            Some(text) => service_test::symbols(Off).intern_derived(
                &mut syms,
                ByteSlice::from(source.as_slice()),
                NameText::from(*text),
            ),
            None => Symbol::NO_SYMBOL,
        })
        .collect();
    let mut cache = PositionWordBuffer::default();
    let mut out = PositionWordBuffer::default();
    let flag = pass.project_position_words(
        &word_syms,
        &syms,
        WordProjectionRequest {
            source_bytes: ByteSlice::from(source.as_slice()),
            mode,
        },
        dict,
        &mut cache,
        &mut out,
    );
    (flag, out.0)
}

#[test]
fn project_position_words_find_only_avoids_interning_and_flags_non_ascii_bare_words() {
    let dictionaries = service_test::dictionaries(Off);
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
    service_test::dictionaries(Off).layer(&FrozenDictionary::default())
}

fn empty_programs() -> Programs {
    let dictionaries = service_test::dictionaries(Off);
    let mut dict = dictionaries.layer(&FrozenDictionary::default());
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    Programs::from(ProgramParts {
        symbols: dictionaries.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::new(),
    })
}

fn bound_programs(
    plan: PreparedProgram,
    nodes: StepNodes,
    inputs: Vec<InputSource>,
    bindings: Vec<BindEntry>,
) -> BoundPrograms {
    BoundPrograms::from(BoundParts {
        plan,
        nodes,
        inputs,
        bindings,
    })
}
fn words() -> impl FileInputsServicePort + Clone + Send + Sync {
    file_inputs::factory::new(
        file_relations::factory::new(service_test::dictionaries(Off), fake_store::table(Off), Off),
        fake_store::trees(Off).lookup().clone(),
        crate::demand::factory::new(Off),
        Off,
    )
}
struct Witness<'a, T>(&'a mut T);
struct Output;

fn subject() -> impl ScreeningPassServicePort<Off> {
    super::factory::new(
        RecordingScreen::default(),
        service_test::symbols(Off),
        word_projection::factory::new(service_test::dictionaries(Off), Off),
        upfront_fill::factory::new(words(), Off),
        Off,
    )
}

#[test]
fn not_lent_produces_complete_lend_state() {
    let state = service::lend_completeness(None);
    assert_eq!(state.parse, ParseRecovery::Whole);
    assert_eq!(state.completeness.kinds, ProjectionCoverage::Complete);
}

#[test]
fn is_normalizable_bare_word_ignores_comments_and_strings_but_flags_identifiers() {
    for safe in ["", "eval", "# \u{00e9}tude", "\"\u{00e9}tude\""] {
        assert_eq!(
            service::is_normalizable_bare_word(NameText::from(safe)),
            NonAsciiBareWord::Absent,
            "token {safe:?} must not trigger NonAsciiBareWord"
        );
    }
    for risky in [
        "\u{ff45}\u{ff56}\u{ff41}\u{ff4c}",
        "\\u0066oo",
        "\u{00e4}\\u0062",
    ] {
        assert_eq!(
            service::is_normalizable_bare_word(NameText::from(risky)),
            NonAsciiBareWord::Present,
            "token {risky:?} must trigger NonAsciiBareWord"
        );
    }
}

struct LazyWriter<'a, W>(&'a mut LazyCheckFacts, W);
impl<'a, W> From<(&'a mut LazyCheckFacts, W)> for LazyWriter<'a, W> {
    fn from((facts, out): (&'a mut LazyCheckFacts, W)) -> Self {
        Self(facts, out)
    }
}
impl<T: TableFill> CatalogFillServicePort for LazyWriter<'_, &mut T> {
    fn fill(self, relation: Relation, _: &Demand, _: &mut Dictionary) -> FactAnswer {
        let Self(facts, out) = self;
        facts.fills += 1_usize;
        for _ in service_test::catalog(Off).kinds(relation) {
            let mut col = out.take();
            col.0.push(CellWord::from(0_u64));
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl<T: TableFill> NamedFillServicePort for LazyWriter<'_, &mut [&mut T]> {
    fn named(self, _: NamedRequest<'_, '_>) -> NamedFillOutcomes {
        NamedFillOutcomes::default()
    }
}

fn release<W>(policy: &W, worker: &mut GroupWorkerState<Store, impl RunServicePort<Store>>)
where
    W: FileInputsServicePort,
{
    W::Reset::from((policy, &mut worker.buffers.writes())).release_all(&mut worker.fact_cache);
}

fn open_language_groups<'s, V>(
    visit: &'s V,
    core: &mut ScanScratchCore<'s, Store, V::Locate, V::Worker>,
    language: FileLanguage,
) where
    V: FileVisitServicePort<Store>,
{
    V::LanguageOpener::from((visit, core)).ensure_language_groups_opened(language);
}

fn file_visit() -> impl FileVisitServicePort<Store> {
    crate::file_visit::factory::new(
        FilePreparation {
            stores: Store::default(),
            bind: StubBind,
            prepare_screens: RecordingScreen::default(),
        },
        fake_store::trees(Off).locate(),
        GroupPreparation {
            catalog: catalog_snapshot::factory::new(service_test::catalog(Off), Off),
            upfront: upfront_fill::factory::new(words(), Off),
            registrar: crossing_origins::factory::new(Off),
        },
        VocabularyResources {
            terms: service_test::catalog(Off).terms(),
            dictionaries: service_test::dictionaries(Off),
            table: fake_store::table(Off),
        },
        file_relations::factory::new(service_test::dictionaries(Off), fake_store::table(Off), Off),
        service_test::worker,
        Off,
    )
}
