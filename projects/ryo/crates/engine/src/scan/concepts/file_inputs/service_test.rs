//! Unit tests for `FileInputs` (`ScreenFileServicePort` + `PlanInputs`, native tree extent regression,
//! refused/partial/malformed fills) and `FileResources` (`Resources` + `RenderRows`).
use super::interface::{
    CacheResetServicePort as _, CatalogFillServicePort as _, FileCacheServicePort as _,
    FileEvalSessionServicePort as _, FileInputsServicePort, FilePlanServicePort as _,
};

use super::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    LentProvider, ProviderLoan, RefusalSlot, RelationCoverage, RunWordsView,
};
use crate::scan::concepts::catalog_snapshot::types::CapturedShape;
use crate::scan::concepts::fact_access::service_test::RefusingFile;
use crate::scan::concepts::file_inputs::types::FailedRelations;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, WordTranslationCache,
};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test;
use crate::scan::service_test::fake_store;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{FileBytes, FileLanguage, HostSource, LanguageWalkSnapshot};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenWord,
};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_language::Demand;
use ryo_language::RenderOutcome;
use ryo_language::RenderRequest;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FileFactsServicePort as FactSource, NamedFillServicePort,
};
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::FillerSentence;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;
use ryo_operators::file_resources::interface::FileResourcesServicePort as _;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::prepare::types::TreeInput;
use ryo_operators::relation_fill::interface::RelationFillServicePort as _;
use ryo_operators::render_rows::interface::RenderRowsServicePort as _;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::{BindingNumber, StepNodes};
use ryo_programs::bind::types::{BoundParts, BoundPlanView, BoundPrograms, InputSource};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, Position, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{
    EmbeddedMapping, EmbeddedText, FileColumns, KindsPresent, Presence,
};
use ryo_tree::trees::interface::TreesServicePort;
use std::cell::OnceCell;
use std::collections::BTreeMap;

struct TestOutput<'a, F, W>(&'a mut F, W);
impl<'a, F, W> From<(&'a mut F, W)> for TestOutput<'a, F, W> {
    fn from((source, out): (&'a mut F, W)) -> Self {
        Self(source, out)
    }
}

enum CountingMode {
    /// Emit one row per fill with `"sym"`.
    Single,
    /// Narrow to 1 row on `Demand::Key` and write 3 rows on whole demand.
    KeySensitive,
}

struct CountingFacts<D> {
    dictionaries: D,
    fills: usize,
    rendered_text: &'static [u8],
    mode: CountingMode,
}

impl<D: InternServicePort<Instruments = Off>, T: TableFill> CatalogFillServicePort
    for TestOutput<'_, CountingFacts<D>, &mut T>
{
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let Self(source, out) = self;
        source.fills += 1_usize;
        let (count, sym_bytes): (usize, &[u8]) = match source.mode {
            CountingMode::Single => (1_usize, b"sym"),
            CountingMode::KeySensitive => (
                match demand {
                    Demand::Key { .. } => 1_usize,
                    Demand::Columns(_) | Demand::Exists => 3_usize,
                },
                b"fn_a",
            ),
        };
        for kind in service_test::catalog(Off).kinds(relation) {
            let mut col = out.take();
            let val = match kind {
                CellKind::Symbol => {
                    let id = source
                        .dictionaries
                        .intern(words, TextBytes::from(sym_bytes));
                    CellWord::from(u64::from(u32::from(id)))
                }
                CellKind::File
                | CellKind::Node
                | CellKind::Span
                | CellKind::Number
                | CellKind::Flag => CellWord::from(0_u64),
            };
            col.resize(count, val);
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl<D: InternServicePort<Instruments = Off>, T: TableFill> NamedFillServicePort
    for TestOutput<'_, CountingFacts<D>, &mut [&mut T]>
{
    fn named(
        self,
        _request: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        let Self(_source, _out) = self;
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes::default()
    }
}
impl<D: InternServicePort<Instruments = Off>> FactSource for CountingFacts<D> {
    type Fill<'a, T>
        = TestOutput<'a, Self, &'a mut T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = TestOutput<'a, Self, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _tree: &FileColumns, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}
    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        let id = self
            .dictionaries
            .intern(words, TextBytes::from(self.rendered_text));
        Ok(RenderOutcome::Rendered(id))
    }
}

struct ModeFacts {
    mode: u8,
}

impl<T: TableFill> CatalogFillServicePort for TestOutput<'_, ModeFacts, &mut T> {
    fn fill(self, relation: Relation, _demand: &Demand, _words: &mut Dictionary) -> FactAnswer {
        let Self(source, out) = self;
        match source.mode {
            0 => FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
            1 => FactAnswer::Refused(AbsenceCause::NotYetRead),
            2 => {
                for _ in service_test::catalog(Off).kinds(relation) {
                    let empty = out.take();
                    out.column(empty);
                }
                FactAnswer::Partial(PartialRows {
                    origin: PartialOrigin::Unspecified,
                    cause: FillerSentence::from("partial".to_owned()),
                    missing: Missing::Any,
                })
            }
            _ => {
                let mut col = out.take();
                col.push(CellWord::from(1_u64));
                out.column(col);
                let extra = out.take();
                out.column(extra);
                FactAnswer::Answered(FillExtent::Whole)
            }
        }
    }
}
impl<T: TableFill> NamedFillServicePort for TestOutput<'_, ModeFacts, &mut [&mut T]> {
    fn named(
        self,
        _request: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        let Self(_source, _out) = self;
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes::default()
    }
}
impl FactSource for ModeFacts {
    type Fill<'a, T>
        = TestOutput<'a, Self, &'a mut T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = TestOutput<'a, Self, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _tree: &FileColumns, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}
    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

#[test]
fn screen_and_plan_inputs_share_one_fill_per_relation() {
    let (mut buffers, reader_store) = file_stores();
    let (mut run_words, mut file_words) = (fresh_words(), fresh_words());
    let existing =
        service_test::dictionaries(Off).intern(&mut run_words, TextBytes::from(&b"prior"[..]));
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fills: 0_usize,
        rendered_text: b"rendered",
        mode: CountingMode::Single,
    };

    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let walk = LanguageWalkSnapshot::default();
    let rel = *service_test::catalog(Off)
        .all()
        .iter()
        .find(|&&rel| service_test::catalog(Off).kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    let mut cache = FileFactCache::from(Count::from(service_test::catalog(Off).all().len()));
    let mut word_cache = WordTranslationCache::default();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let (lang, tree, hosted) = (
        LanguageName::from("test-lang".to_owned()),
        TreesServicePort::empty(&fake_store::trees(Off)),
        BTreeMap::new(),
    );

    let policy = catalog_fixture();
    let screen_policy = catalog_fixture();
    let base_inputs = || FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b"abc"[..]),
        tree: tree.as_ref(),
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &[],
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &[],
        bound: &bound,
        catalog: &snapshot,
        hosted: &hosted,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk: &walk,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    {
        let screen = screening(
            &screen_policy,
            &reader_store,
            buffers.writes(),
            base_inputs(),
            &mut cache,
            RunWordsView::Mutable(&mut run_words),
            ProviderLoan::Lent(LentProvider {
                facts: &mut facts,
                file_words: &mut file_words,
                language: &lang,
                bounds: ExtentBounds {
                    home: FileId::from(0_u32),
                    elements: Count::from(1_usize),
                    bytes: Count::from(3_usize),
                },
                reserved: &reserved,
                word_cache: &mut word_cache,
            }),
        );
        assert_lazy_screen_fill(&screen, existing, rel);
    }
    assert_eq!(facts.fills, 1_usize);
    assert_eval_plan_lent(&policy, &base_inputs(), &mut cache, &mut run_words);
    assert_eq!(facts.fills, 1_usize);
}

fn assert_eval_plan_lent<F>(
    policy: &F,
    inputs: &FileInputs<'_, Store>,
    cache: &mut FileFactCache<Store>,
    _run_words: &mut Dictionary,
) where
    F: FileInputsServicePort,
{
    let session = evaluating(policy, ProviderLoan::<RefusingFile>::Absent);
    let plan = session.plan(inputs, cache);
    assert!(matches!(
        PlanInputs::facts(&plan, 0_u32.into()),
        FactRows::Lent(_)
    ));
}

fn assert_lazy_screen_fill<S>(screen: &S, existing: TextId, rel: Relation)
where
    S: ScreenFileServicePort,
{
    assert_eq!(screen.rows_known(rel), RowsKnown::Unknown);
    {
        let text = screen.word_text(existing);
        assert!(matches!(screen.facts(rel), Facts::Unknown));
        assert_eq!(text.as_ref(), b"prior");
    }
    match screen.facts(rel) {
        Facts::Rows(reader) => assert_eq!(reader.rows(), RowCount::from(1_usize)),
        Facts::Unknown => panic!("expected lazy fill rows"),
    }
    assert_eq!(screen.rows_known(rel), RowsKnown::Rows);
}

#[test]
fn file_resources_renders_and_translates_by_spelling() {
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fills: 0_usize,
        rendered_text: b"fmt(x)",
        mode: CountingMode::Single,
    };
    let mut word_cache = WordTranslationCache::default();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let paths = [SourcePath::from("src/file.src")];
    let policy = catalog_fixture();
    let session = evaluating(
        &policy,
        ProviderLoan::Lent(LentProvider {
            facts: &mut facts,
            file_words: &mut file_words,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(1_usize),
                bytes: Count::from(1_usize),
            },
            reserved: &reserved,
            word_cache: &mut word_cache,
        }),
    );
    let mut resources = session.resources(
        FileResources {
            paths: &paths,
            absent: TextId::from(0_u32),
            source: FileBytes::from(&b"x"[..]),
        },
        &mut run_words,
    );
    let _cap_ok = resources
        .capture_path(CellWord::from(0_u64))
        .expect("capture 0");
    let _cap_err = resources
        .capture_path(CellWord::from(9_u64))
        .expect_err("capture 9");

    let ctx = RenderContext::from("expr".to_owned());
    let req = RenderRequest {
        node: 0_u32.into(),
        context: &ctx,
    };
    let received = resources
        .renderer()
        .render(std::iter::once(req))
        .next()
        .transpose()
        .expect("render");
    let Some(RenderOutcome::Rendered(run_id)) = received else {
        panic!("expected rendered outcome");
    };
    assert_eq!(
        service_test::dictionaries(Off).text(&*resources.symbols(), run_id),
        TextBytes::from(&b"fmt(x)"[..])
    );
}

#[test]
fn resources_resolves_paths_and_refuses_render_without_numbered_file() {
    let mut dict = fresh_words();
    let paths = [SourcePath::from("src/main.txt")];
    let policy = catalog_fixture();
    let session = evaluating(&policy, ProviderLoan::<RefusingFile>::Absent);
    let mut resources = session.resources(
        FileResources {
            paths: &paths,
            absent: TextId::from(0_u32),
            source: FileBytes::from(&b"hello"[..]),
        },
        &mut dict,
    );
    assert_eq!(
        <&[u8]>::from(resources.path(CellWord::from(0_u64))),
        b"src/main.txt"
    );
    assert_eq!(<&[u8]>::from(resources.path(CellWord::from(99_u64))), b"");
    let _capture = resources
        .capture_path(CellWord::from(0_u64))
        .expect("capture path");
    assert!(matches!(
        resources.capture_path(CellWord::from(99_u64)),
        Err(OperatorFault::UnboundCaptureFile)
    ));
    let ctx = RenderContext::from("expr".to_owned());
    let req = RenderRequest {
        node: Position::from(0_u32),
        context: &ctx,
    };
    let mut renderer = resources.renderer();
    let res = renderer
        .render(core::iter::once(req))
        .next()
        .expect("one refusal");
    assert!(matches!(res, Err(OperatorFault::RenderRefused { .. })));
}

/// Exercises one `ModeFacts` mode across lazy fill, `ScreenFileServicePort`, and `PlanInputs`.
fn check_fact_answer_mode(
    mode: u8,
    rel: Relation,
    snapshot: &CatalogSnapshot,
    bound: &BoundPrograms,
    walk: &LanguageWalkSnapshot,
) {
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let (tree, hosted) = (
        TreesServicePort::empty(&fake_store::trees(Off)),
        BTreeMap::new(),
    );
    let (catalog_words, mut facts) = (catalog_fixture(), ModeFacts { mode });
    let mut cache = FileFactCache::from(Count::from(service_test::catalog(Off).all().len()));
    let mut word_cache = WordTranslationCache::default();
    let mut provider = LentProvider {
        facts: &mut facts,
        file_words: &mut file_words,
        language: &lang,
        bounds: ExtentBounds {
            home: FileId::from(0_u32),
            elements: Count::from(1_usize),
            bytes: Count::from(0_usize),
        },
        reserved: &reserved,
        word_cache: &mut word_cache,
    };
    let req = CatalogFillRequest {
        catalog: snapshot,
        relation: rel,
        demand: &Demand::Exists,
        timing: FillTiming::Lazy,
    };
    let outcome = fill_catalog(&catalog_words, &mut buffers.writes(), &mut provider)
        .fill_catalog_relation(&req, (&mut cache).into(), &mut run_words);
    let (policy, screen_policy, refusal_cell) =
        (catalog_fixture(), catalog_fixture(), OnceCell::new());
    let hosted_map = &hosted;
    let base_inputs = || FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b""[..]),
        tree: tree.as_ref(),
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &[],
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &[],
        bound,
        catalog: snapshot,
        hosted: hosted_map,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Capture(&refusal_cell),
        walk,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let known = screening(
        &screen_policy,
        &reader_store,
        buffers.writes(),
        base_inputs(),
        &mut cache,
        RunWordsView::Borrowed(&run_words),
        ProviderLoan::<ModeFacts>::Absent,
    )
    .rows_known(rel);
    {
        let inputs = base_inputs();
        let session = evaluating(&policy, ProviderLoan::<ModeFacts>::Absent);
        let plan = session.plan(&inputs, &mut cache);
        let check = ModeOutcomeCheck {
            mode,
            rel,
            known,
            outcome,
        };
        assert_fact_answer_mode(
            check,
            plan.fact_cache(),
            &reader_store,
            &plan,
            &refusal_cell,
        );
    }
    reset(&catalog_words, &mut buffers.writes()).release_all(&mut cache);
}

/// Mode expectation inputs passed to [`assert_fact_answer_mode`].
struct ModeOutcomeCheck {
    /// Selected `ModeFacts` variant under test.
    mode: u8,
    /// Target catalog relation being checked.
    rel: Relation,
    /// Screening `rows_known` verdict returned before rule evaluation.
    known: RowsKnown,
    /// Outcome returned by `fill_catalog_relation`.
    outcome: Result<(), FileRefusal>,
}

/// Asserts expected lazy-fill state, screening knowledge, and `PlanInputs::facts` per mode.
fn assert_fact_answer_mode<S>(
    check: ModeOutcomeCheck,
    cache: &FileFactCache<S>,
    reader_store: &S,
    plan_inputs: &impl PlanInputs<S>,
    refusal_cell: &OnceCell<FileRefusal>,
) where
    S: WorkerTablesServicePort,
{
    let ModeOutcomeCheck {
        mode,
        rel,
        known,
        outcome,
    } = check;
    match mode {
        0 => {
            let () = outcome.expect("lazy fill must succeed");
            assert_eq!(LazyFillState::from(cache), LazyFillState::Clean);
            assert_eq!(known, RowsKnown::NoRows);
            match PlanInputs::facts(plan_inputs, 0_u32.into()) {
                FactRows::Lent(tbl) => {
                    assert_eq!(reader_store.read(&tbl).rows(), RowCount::from(0_usize));
                }
                FactRows::Refused(err) => panic!("expected empty table, got {err:?}"),
            }
        }
        1 | 2 => {
            let () = outcome.expect("lazy fill must succeed");
            assert_eq!(LazyFillState::from(cache), LazyFillState::Clean);
            assert_eq!(usize::from(Count::from(cache)), 1_usize);
            assert_eq!(known, RowsKnown::Unknown);
            assert!(matches!(
                PlanInputs::facts(plan_inputs, 0_u32.into()),
                FactRows::Lent(_)
            ));
        }
        _ => {
            assert!(matches!(outcome, Err(FileRefusal::Fill { .. })));
            assert_eq!(LazyFillState::from(cache), LazyFillState::Failed);
            assert_eq!(FailedRelations::from(cache).0, vec![rel]);
            assert!(matches!(
                PlanInputs::facts(plan_inputs, 0_u32.into()),
                FactRows::Refused(_)
            ));
            assert!(matches!(refusal_cell.get(), Some(FileRefusal::Fill { .. })));
        }
    }
}

#[test]
fn refused_relation_is_empty_table_and_partial_does_not_mark_hard_lazy_failure() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let walk = LanguageWalkSnapshot::default();
    let rel = *service_test::catalog(Off)
        .all()
        .iter()
        .find(|&&rel| service_test::catalog(Off).kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    for mode in [0_u8, 1_u8, 2_u8, 3_u8] {
        check_fact_answer_mode(mode, rel, &snapshot, &bound, &walk);
    }
}

fn prepare_supply_tree_plan(
    snapshot: &CatalogSnapshot,
    dict: &mut Dictionary,
) -> (BoundPrograms, PlanNodeId) {
    let st_shape = CapturedShape::from((snapshot, Relation::SyntaxTree))
        .0
        .expect("syntax-tree shape")
        .clone();
    let col_ordinals: Vec<ColumnNumber> = (0_usize..Shape::as_ref(&st_shape).len())
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(0_u32)))
        .collect();
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: service_test::catalog(Off).number_of(Relation::SyntaxTree),
        form: TreeForm::Elements,
        columns: &col_ordinals,
    });
    graph.input(&mut logical, src, st_shape);
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    let inputs_list = [src];
    let base_node = graph.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs_list),
            scope: StepScope::PerFile,
        },
    );
    let prepare = service_test::test_prepare();
    let plan = prepare.prepare(&logical, &[], dict).expect("prepare");
    // `ryo_programs::bind` sets `inputs[0] = InputSource::Absent` for `SyntaxTree` with `Supply::Tree`.
    let bound = BoundPrograms::from(BoundParts {
        plan,
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Absent],
        bindings: Vec::new(),
    });
    (bound, base_node)
}

#[test]
fn non_certified_syntax_tree_bound_with_supply_tree_reads_native_tree_cleanly() {
    let (mut buffers, _reader_store) = file_stores();
    let mut dict = fresh_words();
    let dictionaries = service_test::dictionaries(Off);
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    let root_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"root"[..]));
    let tok_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"ident"[..]));
    let kind_words = [
        CellWord::from(u64::from(u32::from(root_kind))),
        CellWord::from(u64::from(u32::from(tok_kind))),
    ];
    let text_kinds = [TextCarriage::Omitted, TextCarriage::Carries];

    let mut tree = TreesServicePort::empty(&fake_store::trees(Off));
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = sink.finished();
    }

    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let walk = LanguageWalkSnapshot::default();
    let (bound, base_node) = prepare_supply_tree_plan(&snapshot, &mut dict);
    let mut cache = FileFactCache::from(Count::from(service_test::catalog(Off).all().len()));
    let hosted = BTreeMap::new();
    let paths = [SourcePath::from("src/tree.src")];
    let policy = catalog_fixture();
    let inputs = FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("src/tree.src"),
        source: FileBytes::from(&b"foo"[..]),
        tree: tree.as_ref(),
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &kind_words,
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &text_kinds,
        bound: &bound,
        catalog: &snapshot,
        hosted: &hosted,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk: &walk,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let session = evaluating(&policy, ProviderLoan::<RefusingFile>::Absent);
    let mut file_inputs = session.plan(&inputs, &mut cache);
    let mut resources = session.resources(
        FileResources {
            paths: &paths,
            absent,
            source: FileBytes::from(&b"foo"[..]),
        },
        &mut dict,
    );
    assert!(matches!(
        file_inputs.native_extent(0_u32.into()),
        NativeExtent::Own
    ));
    buffers.file()(&mut file_inputs, &mut resources)
        .run(BoundPlanView::from(&bound).0, base_node)
        .expect("non-certified SyntaxTree rule must read native tree without MissingInput");

    match buffers.table(base_node) {
        NodeTable::Materialized(tbl) => {
            let reader = buffers.as_ref().read(&tbl);
            assert_eq!(reader.rows(), RowCount::from(2_usize));
        }
        other @ (NodeTable::Absent | NodeTable::Empty) => {
            panic!("expected materialized SyntaxTree rows, got {other:?}")
        }
    }
}

fn build_embedded_expansion_tree_and_bound(
    dict: &mut Dictionary,
    snapshot: &CatalogSnapshot,
) -> (impl TreeReadServicePort, BoundPrograms, PlanNodeId) {
    // Tree with 2 own elements (positions 0, 1) plus 2 embedded expansion elements (positions 2, 3).
    let mut tree = TreesServicePort::empty(&fake_store::trees(Off));
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _root = sink.embed(
            0_u32.into(),
            EmbeddedText {
                text: "bar".into(),
                mapping: EmbeddedMapping::WholeHost,
            },
        );
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = sink.finished();
    }
    let sem_shape = CapturedShape::from((snapshot, Relation::SemanticSyntax))
        .0
        .expect("semantic-syntax shape")
        .clone();
    let col_ordinals: Vec<ColumnNumber> = (0_usize..Shape::as_ref(&sem_shape).len())
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(0_u32)))
        .collect();
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SemanticSyntax,
        slot: service_test::catalog(Off).number_of(Relation::SemanticSyntax),
        form: TreeForm::Elements,
        columns: &col_ordinals,
    });
    graph.input(&mut logical, src, sem_shape);
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    let inputs_list = [src];
    let base_node = graph.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs_list),
            scope: StepScope::PerFile,
        },
    );
    let prepare = service_test::test_prepare();
    let plan = prepare.prepare(&logical, &[], dict).expect("prepare");
    let bound = BoundPrograms::from(BoundParts {
        plan,
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Absent, InputSource::Absent],
        bindings: Vec::new(),
    });
    (tree, bound, base_node)
}

#[test]
fn absent_input_source_respects_embedded_expansions_for_semantic_syntax() {
    let (mut buffers, _reader_store) = file_stores();
    let mut dict = fresh_words();
    let dictionaries = service_test::dictionaries(Off);
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    let root_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"root"[..]));
    let tok_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"ident"[..]));
    let kind_words = [
        CellWord::from(u64::from(u32::from(root_kind))),
        CellWord::from(u64::from(u32::from(tok_kind))),
    ];
    let text_kinds = [TextCarriage::Omitted, TextCarriage::Carries];
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let (tree, bound, base_node) = build_embedded_expansion_tree_and_bound(&mut dict, &snapshot);

    let mut walk = LanguageWalkSnapshot::default();
    let _ins_sem = walk.expansions_included.insert(Relation::SemanticSyntax);
    let _ins_map0 = walk
        .input_relations
        .insert(RelationInput::from(0_u32), Relation::SemanticSyntax);
    let _ins_map1 = walk
        .input_relations
        .insert(RelationInput::from(1_u32), Relation::SyntaxTree);
    let (mut cache, hosted) = (
        FileFactCache::from(Count::from(service_test::catalog(Off).all().len())),
        BTreeMap::new(),
    );
    let paths = [SourcePath::from("src/macro.src")];
    let policy = catalog_fixture();
    let inputs = FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("src/macro.src"),
        source: FileBytes::from(&b"foo"[..]),
        tree: tree.as_ref(),
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &kind_words,
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &text_kinds,
        bound: &bound,
        catalog: &snapshot,
        hosted: &hosted,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk: &walk,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let session = evaluating(&policy, ProviderLoan::<RefusingFile>::Absent);
    let mut file_inputs = session.plan(&inputs, &mut cache);
    let mut resources = session.resources(
        FileResources {
            paths: &paths,
            absent,
            source: FileBytes::from(&b"foo"[..]),
        },
        &mut dict,
    );
    assert!(matches!(
        file_inputs.native_extent(0_u32.into()),
        NativeExtent::Whole
    ));
    assert!(matches!(
        file_inputs.native_extent(1_u32.into()),
        NativeExtent::Own
    ));
    buffers.file()(&mut file_inputs, &mut resources)
        .run(BoundPlanView::from(&bound).0, base_node)
        .expect("SemanticSyntax with expansions runs cleanly");
    let NodeTable::Materialized(tbl) = buffers.table(base_node) else {
        panic!("expected 4 materialized SemanticSyntax rows");
    };
    let reader = buffers.as_ref().read(&tbl);
    assert_eq!(reader.rows(), RowCount::from(4_usize));
}

#[test]
fn lazy_fill_uses_whole_demand_not_keyed_narrowing() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let rel = Relation::Function;
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    let (mut buffers, _reader_store) = file_stores();
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fills: 0_usize,
        rendered_text: b"",
        mode: CountingMode::KeySensitive,
    };
    let mut word_cache = WordTranslationCache::default();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let (lang, tree, hosted) = (
        LanguageName::from("test-lang".to_owned()),
        TreesServicePort::empty(&fake_store::trees(Off)),
        BTreeMap::new(),
    );
    let walk = LanguageWalkSnapshot::default();
    let mut cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));

    let policy = catalog_fixture();
    let inputs = FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b"abc"[..]),
        tree: tree.as_ref(),
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &[],
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &[],
        bound: &bound,
        catalog: &snapshot,
        hosted: &hosted,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk: &walk,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let session = evaluating(
        &policy,
        ProviderLoan::Lent(LentProvider {
            facts: &mut facts,
            file_words: &mut file_words,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(4_usize),
                bytes: Count::from(3_usize),
            },
            reserved: &reserved,
            word_cache: &mut word_cache,
        }),
    );
    let mut inputs = session.plan(&inputs, &mut cache);

    let keyed = Demand::Key {
        column: ColumnNumber::from(2_u32),
        key: CellWord::from(1_u64),
    };
    writing(&mut inputs, buffers.writes(), &mut run_words)
        .fill(0_u32.into(), &keyed)
        .expect("lazy fill succeeds");
    let FactRows::Lent(table) = PlanInputs::facts(&inputs, 0_u32.into()) else {
        panic!("expected cached table");
    };
    assert_eq!(
        buffers.as_ref().read(&table).rows(),
        RowCount::from(3_usize),
        "lazy OnceCell fill must use whole-relation demand, never caching key-narrowed rows"
    );
}

#[test]
fn lazy_fill_missing_claimed_provider_records_partial() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let rel = Relation::Function;
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    let (mut buffers, _reader_store) = file_stores();
    let mut run_words = fresh_words();
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let mut missing_cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));
    let policy = catalog_fixture();
    {
        let inputs = FileInputs {
            file: FileId::from(0_u32),
            path: SourcePath::from("missing.src"),
            source: FileBytes::from(&b""[..]),
            tree: tree.as_ref(),
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            position_words: PositionWords::NotProjected,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound: &bound,
            catalog: &snapshot,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            refusal_out: RefusalSlot::Ignored,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        };
        let session = evaluating(&policy, ProviderLoan::<RefusingFile>::Absent);
        let mut missing_inputs = session.plan(&inputs, &mut missing_cache);
        writing(&mut missing_inputs, buffers.writes(), &mut run_words)
            .fill(0_u32.into(), &Demand::Exists)
            .expect("missing claimed provider returns Ok with PartialRead");
    }
    assert_eq!(
        RelationCoverage::from((&missing_cache, rel)),
        RelationCoverage::Partial
    );
    assert_eq!(usize::from(Count::from(&missing_cache)), 1_usize);
}

/// Fake `FactSource` that records the `Demand` it receives and populates only demanded columns
/// with real sentinel values (leaving unrequested non-node columns zeroed), proving that shared
/// tables are never under-filled when multiple rules read different column subsets.
struct ColumnAwareFacts<D> {
    dictionaries: D,
    /// Demands observed across `fill` calls.
    seen_demands: Vec<Demand>,
}

impl<D: InternServicePort<Instruments = Off>, T: TableFill> CatalogFillServicePort
    for TestOutput<'_, ColumnAwareFacts<D>, &mut T>
{
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let Self(source, out) = self;
        source.seen_demands.push(demand.clone());
        let is_demanded = |idx: usize| match demand {
            Demand::Columns(cols) => cols
                .0
                .iter()
                .any(|col| usize::try_from(u32::from(*col)).ok() == Some(idx)),
            Demand::Exists | Demand::Key { .. } => false,
        };
        for (idx, kind) in service_test::catalog(Off)
            .kinds(relation)
            .iter()
            .enumerate()
        {
            let mut col = out.take();
            let val = if is_demanded(idx) {
                match kind {
                    CellKind::Symbol => {
                        let _sentinel = source
                            .dictionaries
                            .intern(words, TextBytes::from(&b"sentinel"[..]));
                        let id = source
                            .dictionaries
                            .intern(words, TextBytes::from(&b"fn_real"[..]));
                        CellWord::from(u64::from(u32::from(id)))
                    }
                    CellKind::Node => CellWord::from((7_u64 << 32_u32) | 1_u64),
                    CellKind::Span | CellKind::Number | CellKind::Flag => CellWord::from(1_u64),
                    CellKind::File => CellWord::from(7_u64),
                }
            } else {
                CellWord::from(0_u64)
            };
            col.push(val);
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Asked)
    }
}
impl<D: InternServicePort<Instruments = Off>, T: TableFill> NamedFillServicePort
    for TestOutput<'_, ColumnAwareFacts<D>, &mut [&mut T]>
{
    fn named(
        self,
        _request: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        let Self(_source, _out) = self;
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes::default()
    }
}
impl<D: InternServicePort<Instruments = Off>> FactSource for ColumnAwareFacts<D> {
    type Fill<'a, T>
        = TestOutput<'a, Self, &'a mut T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = TestOutput<'a, Self, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn notes(&mut self, _tree: &FileColumns, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}

    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

fn build_two_rule_column_bound(
    snapshot: &CatalogSnapshot,
    rel: Relation,
    cols_rule_a: &[ColumnNumber],
    cols_rule_b: &[ColumnNumber],
) -> BoundPrograms {
    let fn_shape = CapturedShape::from((snapshot, rel))
        .0
        .expect("Function shape")
        .clone();
    let calls = [
        OperatorCall::Base(RelationInput::from(0_u32)),
        OperatorCall::Base(RelationInput::from(1_u32)),
    ];
    let input_arrays = [
        [PlanInput::Tree(TreeInput {
            relation: RelationInput::from(0_u32),
            catalog: rel,
            slot: service_test::catalog(Off).number_of(rel),
            form: TreeForm::Elements,
            columns: cols_rule_a,
        })],
        [PlanInput::Tree(TreeInput {
            relation: RelationInput::from(1_u32),
            catalog: rel,
            slot: service_test::catalog(Off).number_of(rel),
            form: TreeForm::Elements,
            columns: cols_rule_b,
        })],
    ];
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    for (idx, (call, inputs)) in calls.iter().zip(input_arrays.iter()).enumerate() {
        graph.input(&mut logical, inputs[0], fn_shape.clone());
        let node = graph.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
        graph.emit(
            &mut logical,
            RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            node,
            ColumnNumber::from(0_u32),
        );
    }
    let mut prep_dict = fresh_words();
    let prepare = service_test::test_prepare();
    let plan = prepare
        .prepare(&logical, &[], &mut prep_dict)
        .expect("prepare");
    BoundPrograms::from(BoundParts {
        plan,
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel), InputSource::Filled(rel)],
        bindings: Vec::new(),
    })
}

fn fill_two_rules_with_incoming(
    snapshot: &CatalogSnapshot,
    bound: &BoundPrograms,
    incoming: &Demand,
    cols_rule_b: &[ColumnNumber],
) -> ([u64; 16], usize, Vec<Demand>) {
    let (mut buffers, _reader_store) = file_stores();
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let mut facts = ColumnAwareFacts {
        dictionaries: service_test::dictionaries(Off),
        seen_demands: Vec::new(),
    };
    let mut word_cache = WordTranslationCache::default();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let (lang, tree, hosted, walk) = (
        LanguageName::from("test-lang".to_owned()),
        fake_store::trees(Off).empty(),
        BTreeMap::new(),
        LanguageWalkSnapshot::default(),
    );
    let mut cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));
    let policy = catalog_fixture();
    let (row0, width) = {
        let file_inputs = FileInputs {
            file: FileId::from(7_u32),
            path: SourcePath::from("a.src"),
            source: FileBytes::from(&b"abc"[..]),
            tree: tree.as_ref(),
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            position_words: PositionWords::NotProjected,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound,
            catalog: snapshot,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            refusal_out: RefusalSlot::Ignored,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        };
        let session = evaluating(
            &policy,
            ProviderLoan::Lent(LentProvider {
                facts: &mut facts,
                file_words: &mut file_words,
                language: &lang,
                bounds: ExtentBounds {
                    home: FileId::from(7_u32),
                    elements: Count::from(4_usize),
                    bytes: Count::from(3_usize),
                },
                reserved: &reserved,
                word_cache: &mut word_cache,
            }),
        );
        let mut inputs = session.plan(&file_inputs, &mut cache);
        writing(&mut inputs, buffers.writes(), &mut run_words)
            .fill(0_u32.into(), incoming)
            .expect("rule A fill");
        let rule_b = Demand::Columns(ColumnSet(cols_rule_b.to_vec().into_boxed_slice()));
        writing(&mut inputs, buffers.writes(), &mut run_words)
            .fill(1_u32.into(), &rule_b)
            .expect("rule B reuses cached fill");
        let FactRows::Lent(table) = PlanInputs::facts(&inputs, 1_u32.into()) else {
            panic!("expected cached table");
        };
        let reader = buffers.as_ref().read(&table);
        let r0 = RowNumber::from(0_u32);
        let width = usize::from(reader.width());
        let mut row0 = [0_u64; 16];
        for (idx, slot) in row0.iter_mut().take(width).enumerate() {
            let col = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            *slot = u64::from(reader.column(col).at(r0));
        }
        (row0, width)
    };
    (row0, width, facts.seen_demands)
}

#[test]
fn lazy_fill_unions_column_demands_across_rules_and_matches_full_demand() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let rel = Relation::Function;
    let width = service_test::catalog(Off).kinds(rel).len();
    assert!(
        (3_usize..=16_usize).contains(&width),
        "Function relation must have between 3 and 16 columns for partial-vs-full demand test"
    );
    let mid = width / 2_usize;
    let cols_rule_a: Vec<ColumnNumber> = (0_usize..=mid)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let cols_rule_b: Vec<ColumnNumber> = (mid..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let bound = build_two_rule_column_bound(&snapshot, rel, &cols_rule_a, &cols_rule_b);

    let partial = Demand::Columns(ColumnSet(cols_rule_a.clone().into_boxed_slice()));
    let full_cols: Box<[ColumnNumber]> = (0..width)
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)))
        .collect();
    let full = Demand::Columns(ColumnSet(full_cols.clone()));

    let (partial_row, partial_width, partial_demands) =
        fill_two_rules_with_incoming(&snapshot, &bound, &partial, &cols_rule_b);
    let (full_row, full_width, full_demands) =
        fill_two_rules_with_incoming(&snapshot, &bound, &full, &cols_rule_b);

    assert_eq!(partial_width, width);
    assert_eq!(full_width, width);
    assert_eq!(
        partial_demands.len(),
        1_usize,
        "shared OnceCell slot must fill only once"
    );
    assert_eq!(
        full_demands.len(),
        1_usize,
        "full-demand run must also fill once"
    );
    let Demand::Columns(forwarded) = &partial_demands[0] else {
        panic!("PlanInputs::fill must forward Demand::Columns, not hardcoded Demand::Exists");
    };
    assert_eq!(
        forwarded.0.as_ref(),
        full_cols.as_ref(),
        "PlanInputs::fill must union column demands across rules in the group"
    );
    assert_eq!(
        &partial_row[..width],
        &full_row[..width],
        "partial unioned demand and full demand must produce 100% identical cells across all columns"
    );
    assert!(
        partial_row[..width].iter().all(|&cell| cell != 0_u64),
        "every column including FileId and Symbol must be non-zero (proving no column was silently under-filled)"
    );
}

#[test]
fn reset_clears_unavailable_relations_and_lazy_failures_before_reusing_a_worker() {
    let factory = Store::default();
    let mut buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let mut cache = FileFactCache::from(Count::from(1_usize));
    let relation = service_test::catalog(Off).all()[0];
    catalog_fixture().record_unavailable(&mut cache, relation);
    catalog_fixture().record_lazy_failure(&mut cache, relation);
    let kit = Recorder::default();
    reset(&catalog_measured(kit.clone()), &mut buffers.writes())
        .reset(&mut cache, Count::from(3_usize));
    assert_eq!(Count::from(&cache), Count::from(0_usize));
    assert_eq!(
        RelationCoverage::from((&cache, relation)),
        RelationCoverage::Complete
    );
    assert_eq!(LazyFillState::from(&cache), LazyFillState::Clean);
    assert_eq!(FailedRelations::from(&cache).0, Vec::<Relation>::new());
    assert!(cache.slots.get(2_usize).is_some());
    assert!(cache.slots.get(3_usize).is_none());
    let snapshot = kit.snapshot().expect("balanced reset");
    let points = &snapshot
        .threads
        .values()
        .next()
        .expect("this thread")
        .points;
    assert_eq!(points["execute.scan.reset_facts"].calls, 1);
}

fn fresh_words() -> Dictionary {
    service_test::dictionaries(Off).layer(&FrozenDictionary::default())
}

fn file_stores() -> (impl RunServicePort<Store>, Store) {
    let factory = Store::default();
    let buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    (buffers, reader_store)
}

pub(super) fn catalog_fixture() -> impl FileInputsServicePort {
    catalog_measured(Off)
}
fn catalog_measured(kit: impl Instruments) -> impl FileInputsServicePort {
    super::factory::new(
        crate::scan::concepts::file_relations::factory::new(
            service_test::dictionaries(Off),
            fake_store::table(Off),
            Off,
        ),
        fake_store::trees(Off).lookup().clone(),
        crate::demand::factory::new(kit.clone()),
        kit,
    )
}
pub(super) fn reset<'a, R, W>(policy: &'a R, writes: &'a mut W) -> R::Reset<'a, W>
where
    R: FileInputsServicePort,
    W: WorkerWriteServicePort,
{
    R::Reset::from((policy, writes))
}
fn fill_catalog<'a, 'f, R, W, F>(
    policy: &'a R,
    writes: &'a mut W,
    provider: &'a mut LentProvider<'f, F>,
) -> R::Fill<'a, 'f, W, F>
where
    R: FileInputsServicePort,
    W: WorkerWriteServicePort,
    F: FactSource,
{
    R::Fill::from((policy, writes, provider))
}

fn check(service: &impl FileInputsServicePort) {
    let mut cache = FileFactCache::<Store>::from(Count::from(0_usize));
    let relation = service_test::catalog(Off).all()[0];
    service.record_lazy_failure(&mut cache, relation);
    service.record_lazy_failure(&mut cache, relation);
    assert_eq!(FailedRelations::from(&cache).0, vec![relation]);
    assert_eq!(LazyFillState::from(&cache), LazyFillState::Failed);
}
#[test]
fn a_repeated_failure_has_one_relation() {
    check(&catalog_fixture());
}

#[test]
fn take_demanded_catalog_drains_distinct_demands_without_replaying_history() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let rel_a = Relation::Function;
    let rel_b = *snapshot
        .all
        .iter()
        .find(|&&rel| rel != rel_a)
        .expect("at least two catalog relations");
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel_a), InputSource::Filled(rel_b)],
        bindings: Vec::new(),
    });
    let (mut buffers, _reader_store) = file_stores();
    let mut run_words = fresh_words();
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let mut cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));
    let policy = catalog_fixture();
    let file_inputs = FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("drain.src"),
        source: FileBytes::from(&b""[..]),
        tree: tree.as_ref(),
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &[],
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &[],
        bound: &bound,
        catalog: &snapshot,
        hosted: &hosted,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk: &walk,
        file_language: FileLanguage::Unclaimed,
    };
    let session = evaluating(&policy, ProviderLoan::<RefusingFile>::Absent);
    let mut inputs = session.plan(&file_inputs, &mut cache);

    assert_eq!(inputs.take_demanded_catalog(), []);

    // Record relation A via fill and repeat via facts -> deduplicates to [A].
    writing(&mut inputs, buffers.writes(), &mut run_words)
        .fill(0_u32.into(), &Demand::Exists)
        .expect("unclaimed fill succeeds");
    assert!(matches!(
        PlanInputs::facts(&inputs, 0_u32.into()),
        FactRows::Lent(_)
    ));
    assert_eq!(inputs.take_demanded_catalog(), vec![rel_a]);
    // Second drain must be empty (proving genuine consumption, not copying).
    assert_eq!(inputs.take_demanded_catalog(), []);

    // Record relation B -> returns only [B], never replaying A.
    assert!(matches!(
        PlanInputs::facts(&inputs, 1_u32.into()),
        FactRows::Refused(_)
    ));
    assert_eq!(inputs.take_demanded_catalog(), vec![rel_b]);
    assert_eq!(inputs.take_demanded_catalog(), []);
}

fn evaluating<'a, F, P>(policy: &'a P, provider: ProviderLoan<'a, F>) -> P::Eval<'a, F>
where
    F: FactSource + 'a,
    P: FileInputsServicePort,
{
    P::Eval::from((policy, provider))
}
#[test]
fn file_inputs_instruments_accessor_exposes_configured_recorder() {
    let kit = Recorder::default();
    let svc = catalog_measured(kit.clone());
    let point = instrumentation::point_literal(b"file_inputs.instruments_check");
    let tok = svc.instruments().enter(point);
    svc.instruments().leave(tok, &[]);
    let snap = kit.snapshot().expect("snapshot");
    let calls = snap
        .threads
        .values()
        .next()
        .and_then(|thread| thread.points.get("file_inputs.instruments_check"))
        .map_or(0, |span| span.calls);
    assert_eq!(calls, 1);
}

fn build_sample_screen_tree<T>(trees: &T) -> T::File
where
    T: TreesServicePort,
{
    let mut tree = TreesServicePort::empty(trees);
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 5_u32.into());
        sink.leave_node(5_u32.into());
        let _finished = sink.finished();
    }
    tree
}

fn sample_screen_file_inputs<'a>(
    file: FileId,
    path: &'a str,
    tree: &'a FileColumns,
    bound: &'a BoundPrograms,
    snapshot: &'a CatalogSnapshot,
    hosted: &'a BTreeMap<HostSource, Result<<Store as PackTables>::Table, FileRefusal>>,
    walk: &'a LanguageWalkSnapshot,
) -> FileInputs<'a, Store> {
    FileInputs {
        file,
        path: SourcePath::from(path),
        source: FileBytes::from(&b"hello"[..]),
        tree,
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &[],
        field_words: FieldWords::Fixed(&[]),
        text_kinds: &[],
        bound,
        catalog: snapshot,
        hosted,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk,
        file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    }
}

#[test]
fn screen_file_adapter_reads_word_columns_and_intersects() {
    let (mut buffers, reader_store) = file_stores();
    let dicts = service_test::dictionaries(Off);
    let mut dict = fresh_words();
    let hello_id = dicts.intern(&mut dict, TextBytes::from(&b"hello"[..]));
    let frozen = dicts.freeze(dict);
    let trees = fake_store::trees(Off);
    let tree = build_sample_screen_tree(&trees);

    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let walk = LanguageWalkSnapshot::default();
    let rel = Relation::Function;
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    let mut cache = FileFactCache::from(Count::from(snapshot.all.len()));
    let mut file_words = fresh_words();
    let mut word_cache = WordTranslationCache::default();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fills: 0_usize,
        rendered_text: b"render",
        mode: CountingMode::Single,
    };
    let hosted = BTreeMap::new();
    let screen_policy = catalog_fixture();
    let sym_col = service_test::catalog(Off)
        .kinds(rel)
        .iter()
        .position(|kind| *kind == CellKind::Symbol)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .expect("Function has a Symbol column");

    let mut run_dict = dicts.layer(&frozen);
    let file_inputs = sample_screen_file_inputs(
        FileId::from(0_u32),
        "screen.src",
        tree.as_ref(),
        &bound,
        &snapshot,
        &hosted,
        &walk,
    );
    let screen = screening(
        &screen_policy,
        &reader_store,
        buffers.writes(),
        file_inputs,
        &mut cache,
        RunWordsView::Mutable(&mut run_dict),
        ProviderLoan::Lent(LentProvider {
            facts: &mut facts,
            file_words: &mut file_words,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(2_usize),
                bytes: Count::from(5_usize),
            },
            reserved: &reserved,
            word_cache: &mut word_cache,
        }),
    );
    assert_eq!(screen.word_text(hello_id).as_ref(), b"hello");
    assert_eq!(
        screen.find(TextBytes::from(&b"hello"[..])),
        TextLookup::Found(hello_id)
    );
    assert!(matches!(screen.word_column(rel, sym_col), Facts::Unknown));
    assert!(matches!(screen.facts(rel), Facts::Rows(_)));
    let Facts::Rows(mut words) = screen.word_column(rel, sym_col) else {
        panic!("expected symbol column rows after lazy fill");
    };
    let first = words.next().expect("one filled row");
    let ScreenWord::Known(id) = first else {
        panic!("expected ScreenWord::Known");
    };
    assert_eq!(screen.word_text(id).as_ref(), b"sym");
    assert!(screen.read_in_part().is_empty());
    assert_eq!(
        screen.projection_domain(
            BindingNumber(Count::from(0_usize)),
            FrontierPlace {
                rule: 0_u32.into(),
                input: 0_usize.into(),
            },
        ),
        DomainDemand::Unneeded
    );
    assert_eq!(
        screen.intersects(&KindsPresent::default()),
        Presence::Absent
    );
}

#[test]
fn screen_file_adapter_reads_frozen_dictionary() {
    let (mut buffers, reader_store) = file_stores();
    let dicts = service_test::dictionaries(Off);
    let mut dict = fresh_words();
    let hello_id = dicts.intern(&mut dict, TextBytes::from(&b"hello"[..]));
    let frozen = dicts.freeze(dict);
    let trees = fake_store::trees(Off);
    let tree = build_sample_screen_tree(&trees);

    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let walk = LanguageWalkSnapshot::default();
    let rel = Relation::Function;
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    let mut partial_facts = ModeFacts { mode: 2 };
    let mut partial_cache = FileFactCache::from(Count::from(snapshot.all.len()));
    let mut file_words = fresh_words();
    let mut word_cache = WordTranslationCache::default();
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let hosted = BTreeMap::new();
    let screen_policy = catalog_fixture();
    let partial_inputs = sample_screen_file_inputs(
        FileId::from(1_u32),
        "partial.src",
        tree.as_ref(),
        &bound,
        &snapshot,
        &hosted,
        &walk,
    );
    let screen_frozen = screening(
        &screen_policy,
        &reader_store,
        buffers.writes(),
        partial_inputs,
        &mut partial_cache,
        RunWordsView::Frozen(&frozen),
        ProviderLoan::Lent(LentProvider {
            facts: &mut partial_facts,
            file_words: &mut file_words,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(1_u32),
                elements: Count::from(2_usize),
                bytes: Count::from(5_usize),
            },
            reserved: &reserved,
            word_cache: &mut word_cache,
        }),
    );
    assert_eq!(screen_frozen.word_text(hello_id).as_ref(), b"hello");
    assert_eq!(
        screen_frozen.find(TextBytes::from(&b"hello"[..])),
        TextLookup::Found(hello_id)
    );
    assert_eq!(
        screen_frozen.find(TextBytes::from(&b"missing"[..])),
        TextLookup::Missing
    );
}

fn screening<'a, 'f, F, P, W>(
    policy: &'a P,
    store: &'a Store,
    writes: W,
    inputs: FileInputs<'a, Store>,
    cache: &'a mut FileFactCache<Store>,
    run_words: RunWordsView<'a>,
    provider: ProviderLoan<'f, F>,
) -> P::Screen<'a, 'f, Store, F, W>
where
    F: FactSource + 'f,
    'f: 'a,
    P: FileInputsServicePort,
    W: WorkerWriteServicePort<Store = Store> + 'a,
{
    P::Screen::from((policy, store, writes, inputs, cache, run_words, provider))
}
fn writing<'a, P, W>(inputs: &'a mut P, writes: W, words: &'a mut Dictionary) -> P::Fill<'a, W>
where
    P: PlanInputs<Store>,
    W: WorkerWriteServicePort<Store = Store> + 'a,
{
    P::Fill::from((inputs, writes, words))
}
