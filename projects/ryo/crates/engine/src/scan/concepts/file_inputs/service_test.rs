//! Unit tests for `FileInputs` (`ScreenFileServicePort` + `PlanInputs`, native tree extent regression,
//! refused/partial/malformed fills) and `FileResources` (`Resources` + `RenderRows`).
use super::interface::{
    CacheResetServicePort as _, CatalogFillServicePort as _, FileCacheServicePort as _,
    FileInputsServicePort,
};

use super::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    LentProvider, RelationCoverage, RunWordsView,
};
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::fact_access::service_test::RefusingFile;
use crate::scan::concepts::file_inputs::types::FailedRelations;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test;
use crate::scan::service_test::fake_store;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{FileBytes, FileLanguage};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{Completeness, Facts, ParseRecovery, ProjectionCoverage, RowsKnown};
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
use ryo_language::connection::types::FileRows;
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
use ryo_plan::lower::types::StepNodes;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::InputSource;
use ryo_programs::bind::types::{BoundParts, BoundPlanView};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, Position, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText, FileColumns};
use ryo_tree::trees::interface::TreesServicePort;
use std::cell::RefCell;
use std::collections::BTreeMap;

struct TestOutput<'a, F, W>(&'a mut F, W);
impl<'a, F, W> From<(&'a mut F, W)> for TestOutput<'a, F, W> {
    fn from((source, out): (&'a mut F, W)) -> Self {
        Self(source, out)
    }
}

struct CountingFacts<D> {
    dictionaries: D,
    fills: usize,
    rendered_text: &'static [u8],
}

impl<D: InternServicePort<Instruments = Off>, T: TableFill> CatalogFillServicePort
    for TestOutput<'_, CountingFacts<D>, &mut T>
{
    fn fill(self, relation: Relation, _demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let Self(source, out) = self;
        source.fills += 1_usize;
        for kind in service_test::catalog(Off).kinds(relation) {
            let mut col = out.take();
            let val = match kind {
                CellKind::Symbol => {
                    let id = source
                        .dictionaries
                        .intern(words, TextBytes::from(&b"sym"[..]));
                    CellWord::from(u64::from(u32::from(id)))
                }
                CellKind::File
                | CellKind::Node
                | CellKind::Span
                | CellKind::Number
                | CellKind::Flag => CellWord::from(0_u64),
            };
            col.push(val);
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl<D: InternServicePort<Instruments = Off>, T: TableFill> NamedFillServicePort
    for TestOutput<'_, CountingFacts<D>, &mut [&mut T]>
{
    fn named(self, _request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let Self(_source, _out) = self;
        Vec::new()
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
    fn named(self, _request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let Self(_source, _out) = self;
        Vec::new()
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
    let mut run_words = fresh_words();
    let existing =
        service_test::dictionaries(Off).intern(&mut run_words, TextBytes::from(&b"prior"[..]));
    let mut file_words = fresh_words();
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fills: 0_usize,
        rendered_text: b"rendered",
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
    let cache = FileFactCache::from(Count::from(service_test::catalog(Off).all().len()));
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let buffers_cell = RefCell::new(buffers.writes());
    let run_words_cell = RefCell::new(&mut run_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let hosted = BTreeMap::new();

    let policy = catalog_fixture();
    let inputs = screening(
        &policy,
        &reader_store,
        FileInputs {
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
            position_words: None,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound: &bound,
            catalog: &snapshot,

            cache: &cache,
            provider: Some(LentProvider {
                facts: &facts_cell,
                file_words: &file_words_cell,
                language: &lang,
                bounds: ExtentBounds {
                    home: FileId::from(0_u32),
                    elements: Count::from(1_usize),
                    bytes: Count::from(3_usize),
                },
                reserved: &reserved,
                word_cache: &word_cache_cell,
            }),
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Lazy(&run_words_cell),
            lazy_buffers: Some(&buffers_cell),
            refusal_out: None,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            demanded_catalog: RefCell::new(Vec::new()),
        },
    );

    assert_eq!(inputs.rows_known(rel), RowsKnown::Unknown);
    {
        let text = inputs.word_text(existing);
        assert!(matches!(
            ScreenFileServicePort::facts(&inputs, rel),
            Facts::Unknown
        ));
        assert_eq!(text.as_ref(), b"prior");
        assert_eq!(facts_cell.borrow().fills, 0);
    }
    match ScreenFileServicePort::facts(&inputs, rel) {
        Facts::Rows(reader) => assert_eq!(reader.rows(), RowCount::from(1_usize)),
        Facts::Unknown => panic!("expected lazy fill rows"),
    }
    assert_eq!(inputs.rows_known(rel), RowsKnown::Rows);
    assert!(matches!(
        PlanInputs::facts(&inputs, 0_u32.into()),
        FactRows::Lent(_)
    ));
    assert_eq!(facts_cell.borrow().fills, 1_usize);
}

#[test]
fn file_resources_renders_and_translates_by_spelling() {
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fills: 0_usize,
        rendered_text: b"fmt(x)",
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let paths = [SourcePath::from("src/file.src")];
    let policy = catalog_fixture();
    let mut resources = rendering(
        &policy,
        FileResources {
            symbols: &mut run_words,
            paths: &paths,
            absent: TextId::from(0_u32),
            source: FileBytes::from(&b"x"[..]),
            facts: Some(&facts_cell),
            file_words: Some(&file_words_cell),
        },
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
    let mut resources = rendering(
        &policy,
        FileResources::<RefusingFile> {
            symbols: &mut dict,
            paths: &paths,
            absent: TextId::from(0_u32),
            source: FileBytes::from(&b"hello"[..]),
            facts: None,
            file_words: None,
        },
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

#[expect(
    clippy::too_many_lines,
    reason = "Single test exercises all four FactAnswer modes (Refused, Partial, NotYetRead, malformed Fill) over one fixture."
)]
#[test]
fn refused_relation_is_empty_table_and_partial_does_not_mark_hard_lazy_failure() {
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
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
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let hosted = BTreeMap::new();

    for mode in [0_u8, 1_u8, 2_u8, 3_u8] {
        let mut facts = ModeFacts { mode };
        let mut cache = FileFactCache::from(Count::from(service_test::catalog(Off).all().len()));
        let facts_cell = RefCell::new(&mut facts);
        let file_words_cell = RefCell::new(&mut file_words);
        let word_cache_cell = RefCell::new(WordTranslationCache::default());
        let provider = LentProvider {
            facts: &facts_cell,
            file_words: &file_words_cell,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(1_usize),
                bytes: Count::from(0_usize),
            },
            reserved: &reserved,
            word_cache: &word_cache_cell,
        };
        let fill_req = CatalogFillRequest {
            catalog: &snapshot,
            relation: rel,
            demand: &Demand::Exists,
            facts: &cache,
            timing: FillTiming::Lazy,
        };
        let catalog_words = catalog_fixture();
        let outcome = fill_catalog(&catalog_words, &mut buffers.writes(), &provider)
            .fill_catalog_relation(&fill_req, &mut run_words);
        let refusal_cell = RefCell::new(None);
        let preview_writes = RefCell::new(buffers.writes());
        let policy = catalog_fixture();
        let inputs = screening(
            &policy,
            &reader_store,
            FileInputs::<_, ModeFacts, _> {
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
                position_words: None,
                kind_words: &[],
                field_words: FieldWords::Fixed(&[]),
                text_kinds: &[],
                bound: &bound,
                catalog: &snapshot,

                cache: &cache,
                provider: None,
                hosted: &hosted,
                binding_hosted: &[],
                named_tables: &[],
                named_errors: &[],
                project_tables: &[],
                run_words_view: RunWordsView::Borrowed(&run_words),
                lazy_buffers: Some(&preview_writes),
                refusal_out: Some(&refusal_cell),
                walk: &walk,
                file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
                demanded_catalog: RefCell::new(Vec::new()),
            },
        );
        match mode {
            0 => {
                let () = outcome.expect("lazy fill must succeed");
                assert_eq!(LazyFillState::from(&cache), LazyFillState::Clean);
                assert_eq!(inputs.rows_known(rel), RowsKnown::NoRows);
                match PlanInputs::facts(&inputs, 0_u32.into()) {
                    FactRows::Lent(tbl) => {
                        assert_eq!(reader_store.read(&tbl).rows(), RowCount::from(0_usize));
                    }
                    FactRows::Refused(err) => panic!("expected empty table, got {err:?}"),
                }
            }
            1 | 2 => {
                let () = outcome.expect("lazy fill must succeed");
                assert_eq!(LazyFillState::from(&cache), LazyFillState::Clean);
                assert_eq!(usize::from(Count::from(&cache)), 1_usize);
                assert_eq!(inputs.rows_known(rel), RowsKnown::Unknown);
                assert!(matches!(
                    PlanInputs::facts(&inputs, 0_u32.into()),
                    FactRows::Lent(_)
                ));
            }
            _ => {
                assert!(matches!(outcome, Err(FileRefusal::Fill { .. })));
                assert_eq!(LazyFillState::from(&cache), LazyFillState::Failed);
                assert_eq!(FailedRelations::from(&cache).0, vec![rel]);
                assert!(matches!(
                    PlanInputs::facts(&inputs, 0_u32.into()),
                    FactRows::Refused(_)
                ));
                assert!(matches!(
                    refusal_cell.borrow().clone(),
                    Some(FileRefusal::Fill { .. })
                ));
            }
        }
        drop(inputs);
        drop(preview_writes);
        reset(&catalog_words, &mut buffers.writes()).release_all(&mut cache);
    }
}

fn prepare_supply_tree_plan(
    snapshot: &CatalogSnapshot,
    dict: &mut Dictionary,
) -> (BoundPrograms, PlanNodeId) {
    let st_shape = CatalogView::from((snapshot, Relation::SyntaxTree))
        .shape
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
    let (mut buffers, reader_store) = file_stores();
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
    let cache = FileFactCache::from(Count::from(service_test::catalog(Off).all().len()));
    let hosted = BTreeMap::new();
    let view_dict = fresh_words();

    let policy = catalog_fixture();
    let mut file_inputs = planning(
        &policy,
        &reader_store,
        FileInputs::<_, RefusingFile> {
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
            position_words: None,
            kind_words: &kind_words,
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &text_kinds,
            bound: &bound,
            catalog: &snapshot,

            cache: &cache,
            provider: None,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Borrowed(&view_dict),
            lazy_buffers: None,
            refusal_out: None,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            demanded_catalog: RefCell::new(Vec::new()),
        },
    );
    assert!(matches!(
        file_inputs.native_extent(0_u32.into()),
        NativeExtent::Own
    ));

    let paths = [SourcePath::from("src/tree.src")];
    let policy = catalog_fixture();
    let mut resources = rendering(
        &policy,
        FileResources::<RefusingFile> {
            symbols: &mut dict,
            paths: &paths,
            absent,
            source: FileBytes::from(&b"foo"[..]),
            facts: None,
            file_words: None,
        },
    );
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
    let sem_shape = CatalogView::from((snapshot, Relation::SemanticSyntax))
        .shape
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
    let (mut buffers, reader_store) = file_stores();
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
    let (cache, hosted, view_dict) = (
        FileFactCache::from(Count::from(service_test::catalog(Off).all().len())),
        BTreeMap::new(),
        fresh_words(),
    );
    let policy = catalog_fixture();
    let mut file_inputs = planning(
        &policy,
        &reader_store,
        FileInputs::<_, RefusingFile> {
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
            position_words: None,
            kind_words: &kind_words,
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &text_kinds,
            bound: &bound,
            catalog: &snapshot,

            cache: &cache,
            provider: None,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Borrowed(&view_dict),
            lazy_buffers: None,
            refusal_out: None,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            demanded_catalog: RefCell::new(Vec::new()),
        },
    );
    assert!(matches!(
        file_inputs.native_extent(0_u32.into()),
        NativeExtent::Whole
    ));
    assert!(matches!(
        file_inputs.native_extent(1_u32.into()),
        NativeExtent::Own
    ));
    let paths = [SourcePath::from("src/macro.src")];
    let policy = catalog_fixture();
    let mut resources = rendering(
        &policy,
        FileResources::<RefusingFile> {
            symbols: &mut dict,
            paths: &paths,
            absent,
            source: FileBytes::from(&b"foo"[..]),
            facts: None,
            file_words: None,
        },
    );
    buffers.file()(&mut file_inputs, &mut resources)
        .run(BoundPlanView::from(&bound).0, base_node)
        .expect("SemanticSyntax with expansions runs cleanly");
    let NodeTable::Materialized(tbl) = buffers.table(base_node) else {
        panic!("expected 4 materialized SemanticSyntax rows");
    };
    let reader = buffers.as_ref().read(&tbl);
    assert_eq!(reader.rows(), RowCount::from(4_usize));
}

/// Fake `FactSource` that narrows to 1 row on `Demand::Key` and writes 3 rows on whole demand.
struct KeySensitiveFacts<D> {
    dictionaries: D,
}

impl<D: InternServicePort<Instruments = Off>, T: TableFill> CatalogFillServicePort
    for TestOutput<'_, KeySensitiveFacts<D>, &mut T>
{
    fn fill(self, relation: Relation, demand: &Demand, words: &mut Dictionary) -> FactAnswer {
        let Self(source, out) = self;
        let count = match demand {
            Demand::Key { .. } => 1_usize,
            Demand::Columns(_) | Demand::Exists => 3_usize,
        };
        for kind in service_test::catalog(Off).kinds(relation) {
            let mut col = out.take();
            let val = match kind {
                CellKind::Symbol => {
                    let id = source
                        .dictionaries
                        .intern(words, TextBytes::from(&b"fn_a"[..]));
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
    for TestOutput<'_, KeySensitiveFacts<D>, &mut [&mut T]>
{
    fn named(self, _request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let Self(_source, _out) = self;
        Vec::new()
    }
}
impl<D: InternServicePort<Instruments = Off>> FactSource for KeySensitiveFacts<D> {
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
fn lazy_fill_uses_whole_demand_not_keyed_narrowing() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let rel = Relation::Function;
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(rel)],
        bindings: Vec::new(),
    });
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let mut facts = KeySensitiveFacts {
        dictionaries: service_test::dictionaries(Off),
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));
    let view_dict = fresh_words();

    let policy = catalog_fixture();
    let mut inputs = planning(
        &policy,
        &reader_store,
        FileInputs {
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
            position_words: None,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound: &bound,
            catalog: &snapshot,

            cache: &cache,
            provider: Some(LentProvider {
                facts: &facts_cell,
                file_words: &file_words_cell,
                language: &lang,
                bounds: ExtentBounds {
                    home: FileId::from(0_u32),
                    elements: Count::from(4_usize),
                    bytes: Count::from(3_usize),
                },
                reserved: &reserved,
                word_cache: &word_cache_cell,
            }),
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Borrowed(&view_dict),
            lazy_buffers: None,
            refusal_out: None,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            demanded_catalog: RefCell::new(Vec::new()),
        },
    );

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
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let tree = TreesServicePort::empty(&fake_store::trees(Off));
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let view_dict = fresh_words();
    let missing_cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));
    let policy = catalog_fixture();
    let mut missing_inputs = planning(
        &policy,
        &reader_store,
        FileInputs::<_, RefusingFile> {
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
            position_words: None,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound: &bound,
            catalog: &snapshot,

            cache: &missing_cache,
            provider: None,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Borrowed(&view_dict),
            lazy_buffers: None,
            refusal_out: None,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            demanded_catalog: RefCell::new(Vec::new()),
        },
    );
    writing(&mut missing_inputs, buffers.writes(), &mut run_words)
        .fill(0_u32.into(), &Demand::Exists)
        .expect("missing claimed provider returns Ok with PartialRead");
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
    fn named(self, _request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let Self(_source, _out) = self;
        Vec::new()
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
    let fn_shape = CatalogView::from((snapshot, rel))
        .shape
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
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let _reserved_zero = service_test::dictionaries(Off)
        .intern(&mut run_words, TextBytes::from(&b"reserved_zero"[..]));
    let mut file_words = fresh_words();
    let mut facts = ColumnAwareFacts {
        dictionaries: service_test::dictionaries(Off),
        seen_demands: Vec::new(),
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved = fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let (lang, tree, hosted, walk) = (
        LanguageName::from("test-lang".to_owned()),
        fake_store::trees(Off).empty(),
        BTreeMap::new(),
        LanguageWalkSnapshot::default(),
    );
    let cache = FileFactCache::<_>::from(Count::from(snapshot.all.len()));
    let view_dict = fresh_words();
    let policy = catalog_fixture();
    let mut inputs = planning(
        &policy,
        &reader_store,
        FileInputs {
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
            position_words: None,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound,
            catalog: snapshot,

            cache: &cache,
            provider: Some(LentProvider {
                facts: &facts_cell,
                file_words: &file_words_cell,
                language: &lang,
                bounds: ExtentBounds {
                    home: FileId::from(7_u32),
                    elements: Count::from(4_usize),
                    bytes: Count::from(3_usize),
                },
                reserved: &reserved,
                word_cache: &word_cache_cell,
            }),
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Borrowed(&view_dict),
            lazy_buffers: None,
            refusal_out: None,
            walk: &walk,
            file_language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            demanded_catalog: RefCell::new(Vec::new()),
        },
    );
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
    (row0, width, facts_cell.borrow().seen_demands.clone())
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
    catalog_fixture().record_unavailable(&cache, relation);
    catalog_fixture().record_lazy_failure(&cache, relation);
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
    provider: &'a LentProvider<'a, 'f, F>,
) -> R::Fill<'a, 'f, W, F>
where
    R: FileInputsServicePort,
    W: WorkerWriteServicePort,
    F: FactSource,
{
    R::Fill::from((policy, writes, provider))
}

fn check(service: &impl FileInputsServicePort) {
    let cache = FileFactCache::<Store>::from(Count::from(0_usize));
    let relation = service_test::catalog(Off).all()[0];
    service.record_lazy_failure(&cache, relation);
    service.record_lazy_failure(&cache, relation);
    assert_eq!(FailedRelations::from(&cache).0, vec![relation]);
    assert_eq!(LazyFillState::from(&cache), LazyFillState::Failed);
}
#[test]
fn a_repeated_failure_has_one_relation() {
    check(&catalog_fixture());
}

fn rendering<'a, 'f, F, P>(
    policy: &'a P,
    resources: FileResources<'a, 'f, F>,
) -> P::Resources<'a, 'f, F>
where
    F: FactSource,
    P: FileInputsServicePort,
{
    P::Resources::from((policy, resources))
}
fn planning<'a, 'f, F, P>(
    policy: &'a P,
    store: &'a Store,
    inputs: FileInputs<'a, 'f, Store, F>,
) -> P::Plan<'a, 'f, Store, F>
where
    F: FactSource,
    P: FileInputsServicePort,
{
    P::Plan::from((policy, store, inputs))
}
fn screening<'a, 'f, F, P, W>(
    policy: &'a P,
    store: &'a Store,
    inputs: FileInputs<'a, 'f, Store, F, W>,
) -> P::Screen<'a, 'f, Store, F, W>
where
    F: FactSource,
    P: FileInputsServicePort,
    W: WorkerWriteServicePort<Store = Store>,
{
    P::Screen::from((policy, store, inputs))
}
fn writing<'a, P, W>(inputs: &'a mut P, writes: W, words: &'a mut Dictionary) -> P::Fill<'a, W>
where
    P: PlanInputs<Store>,
    W: WorkerWriteServicePort<Store = Store> + 'a,
{
    P::Fill::from((inputs, writes, words))
}
