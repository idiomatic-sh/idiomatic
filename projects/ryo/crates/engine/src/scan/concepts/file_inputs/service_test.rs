//! Unit tests for `FileInputs` (`ScreenFile` + `PlanInputs`, native tree extent regression,
//! refused/partial/malformed fills) and `FileResources` (`Resources` + `RenderRows`).

use super::service::CatalogWords;
use super::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    LentProvider, RelationCoverage, RunWordsView,
};
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileBytes;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{Completeness, Facts, ParseRecovery, ProjectionCoverage, RowsKnown};
use instrumentation::Off;
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FactSource, FileCompleteness, FileRows, FillCompleteness,
    FillExtent, FillerSentence, NamedRequest, PartialRows, RenderOutcome, RenderRequest,
    SourcePath, SyntaxCompleteness, WalkError,
};
use ryo_operators::{
    FactRows, FieldWords, LogicalNode, NativeExtent, NodeTable, OperatorCall, OperatorFault,
    PlanInput, PlanInputList, PlanInputs, Prepare as _, PrepareService, PreparedProgram,
    RelationInput, RenderContext, RenderRows as _, Resources as _, Run as _, RunService, StepScope,
    StopsService, TextCarriage, TreeForm, TreeInput,
};
use ryo_programs::InputSource;
use ryo_relations::{
    CatalogService, catalog::interface::Catalog as _, catalog::types::Relation,
    cells::types::FileId, description::types::LanguageName, row_writer::types::Missing,
    terms::types::AbsenceCause,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, Count, Position, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
    table_fill::interface::TableFillServicePort as TableFill,
    tables::{interface::TablesServicePort as _, types::WorkerShare},
    worker_tables::interface::WorkerTablesServicePort as _,
};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::cell::RefCell;
use std::collections::BTreeMap;

struct CountingFacts<D> {
    dictionaries: D,
    fills: usize,
    rendered_text: &'static [u8],
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> FactSource
    for CountingFacts<D>
{
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        relation: Relation,
        _demand: &Demand,
        words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.fills += 1_usize;
        for kind in CatalogService.kinds(relation) {
            let mut col = out.take();
            let val = match kind {
                CellKind::Symbol => {
                    let id = self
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
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(
        &mut self,
        _tree: &ryo_tree::tree_read::types::FileColumns,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }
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

impl FactSource for ModeFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        relation: Relation,
        _demand: &Demand,
        _words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        match self.mode {
            0 => FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
            1 => FactAnswer::Refused(AbsenceCause::NotYetRead),
            2 => {
                for _ in CatalogService.kinds(relation) {
                    let empty = out.take();
                    out.column(empty);
                }
                FactAnswer::Partial(PartialRows {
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
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(
        &mut self,
        _tree: &ryo_tree::tree_read::types::FileColumns,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }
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
    let mut file_words = fresh_words();
    let mut facts = CountingFacts {
        dictionaries: ryo_symbols::factory::new(Off),
        fills: 0_usize,
        rendered_text: b"rendered",
    };

    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let walk = LanguageWalkSnapshot::default();
    let rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| CatalogService.kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let cache = FileFactCache::new(Count::from(CatalogService.all().len()));
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let buffers_cell = RefCell::new(&mut buffers);
    let run_words_cell = RefCell::new(&mut run_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved =
        crate::scan::service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let hosted = BTreeMap::new();

    let inputs = FileInputs {
        catalog_words: &CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        ),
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
        reader_store: &reader_store,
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
        file_language: crate::scan::types::FileLanguage::Claimed(
            ryo_language::LanguageNumber::from(0_u32),
        ),
        demanded_catalog: RefCell::new(Vec::new()),
    };

    assert_eq!(inputs.rows_known(rel), RowsKnown::Unknown);
    match ScreenFile::facts(&inputs, rel) {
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
        dictionaries: ryo_symbols::factory::new(Off),
        fills: 0_usize,
        rendered_text: b"fmt(x)",
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let paths = [SourcePath::from("src/file.src")];
    let mut resources = FileResources {
        dictionaries: &ryo_symbols::factory::new(Off),
        symbols: &mut run_words,
        paths: &paths,
        absent: TextId::from(0_u32),
        source: FileBytes::from(&b"x"[..]),
        facts: Some(&facts_cell),
        file_words: Some(&file_words_cell),
    };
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
    let mut received = None;
    {
        let mut renderer = resources.renderer();
        renderer
            .render(std::iter::once(req), |outcome| {
                received = Some(outcome);
                Ok(())
            })
            .expect("render");
    }
    let Some(RenderOutcome::Rendered(run_id)) = received else {
        panic!("expected rendered outcome");
    };
    assert_eq!(
        ryo_symbols::factory::new(Off).text(&*resources.symbols(), run_id),
        TextBytes::from(&b"fmt(x)"[..])
    );
}

#[test]
fn resources_resolves_paths_and_refuses_render_without_numbered_file() {
    let mut dict = fresh_words();
    let paths = [SourcePath::from("src/main.txt")];
    let mut resources = FileResources::<NoFactSource, _> {
        dictionaries: &ryo_symbols::factory::new(Off),
        symbols: &mut dict,
        paths: &paths,
        absent: TextId::from(0_u32),
        source: FileBytes::from(&b"hello"[..]),
        facts: None,
        file_words: None,
    };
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
    let res = renderer.render(core::iter::once(req), |_| Ok(()));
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
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let walk = LanguageWalkSnapshot::default();
    let rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| CatalogService.kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let reserved =
        crate::scan::service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let hosted = BTreeMap::new();

    for mode in [0_u8, 1_u8, 2_u8, 3_u8] {
        let mut facts = ModeFacts { mode };
        let mut cache = FileFactCache::new(Count::from(CatalogService.all().len()));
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
            provider: &provider,
            facts: &cache,
            timing: FillTiming::Lazy,
        };
        let catalog_words = CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        );
        let outcome = catalog_words.fill_catalog_relation(&fill_req, &mut buffers, &mut run_words);
        let refusal_cell = RefCell::new(None);
        let inputs = FileInputs::<_, ModeFacts, _, _, _> {
            catalog_words: &catalog_words,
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
            reader_store: &reader_store,
            cache: &cache,
            provider: None,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            run_words_view: RunWordsView::Borrowed(&run_words),
            lazy_buffers: None,
            refusal_out: Some(&refusal_cell),
            walk: &walk,
            file_language: crate::scan::types::FileLanguage::Claimed(
                ryo_language::LanguageNumber::from(0_u32),
            ),
            demanded_catalog: RefCell::new(Vec::new()),
        };
        match mode {
            0 => {
                let () = outcome.expect("lazy fill must succeed");
                assert_eq!(cache.lazy_state(), LazyFillState::Clean);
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
                assert_eq!(cache.lazy_state(), LazyFillState::Clean);
                assert_eq!(usize::from(cache.partials_len()), 1_usize);
                assert_eq!(inputs.rows_known(rel), RowsKnown::Unknown);
                assert!(matches!(
                    PlanInputs::facts(&inputs, 0_u32.into()),
                    FactRows::Lent(_)
                ));
            }
            _ => {
                assert!(matches!(outcome, Err(FileRefusal::Fill { .. })));
                assert_eq!(cache.lazy_state(), LazyFillState::Failed);
                assert_eq!(cache.lazy_failed_snapshot(), vec![rel]);
                assert!(matches!(
                    PlanInputs::facts(&inputs, 0_u32.into()),
                    FactRows::Refused(_)
                ));
                assert!(matches!(
                    refusal_cell.into_inner(),
                    Some(FileRefusal::Fill { .. })
                ));
            }
        }
        cache.release_all(&mut buffers);
    }
}

fn prepare_supply_tree_plan(
    snapshot: &CatalogSnapshot,
    dict: &mut Dictionary,
) -> (ryo_programs::BoundPrograms, ryo_operators::PlanNodeId) {
    let st_shape = snapshot
        .shape(Relation::SyntaxTree)
        .expect("syntax-tree shape")
        .clone();
    let col_ordinals: Vec<ColumnNumber> = (0_usize
        ..ryo_table::table::schema::Shape::as_ref(&st_shape).len())
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(0_u32)))
        .collect();
    let mut logical = ryo_operators::prepare::service::logical_program();
    let src = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: CatalogService.number_of(Relation::SyntaxTree),
        form: TreeForm::Elements,
        columns: &col_ordinals,
    });
    ryo_operators::prepare::service::input(&mut logical, src, st_shape);
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    let inputs_list = [src];
    let base_node = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs_list),
            scope: StepScope::PerFile,
        },
    );
    let kernels = crate::scan::service_test::test_kernels();
    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off);
    let plan = prepare.prepare(&logical, &[], dict).expect("prepare");
    // `ryo_programs::bind` sets `inputs[0] = InputSource::Absent` for `SyntaxTree` with `Supply::Tree`.
    let bound = ryo_programs::bound_programs(
        plan,
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Absent],
        Vec::new(),
    );
    (bound, base_node)
}

#[test]
fn non_certified_syntax_tree_bound_with_supply_tree_reads_native_tree_cleanly() {
    let (mut buffers, reader_store) = file_stores();
    let mut dict = fresh_words();
    let dictionaries = ryo_symbols::factory::new(Off);
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    let root_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"root"[..]));
    let tok_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"ident"[..]));
    let kind_words = [
        CellWord::from(u64::from(u32::from(root_kind))),
        CellWord::from(u64::from(u32::from(tok_kind))),
    ];
    let text_kinds = [TextCarriage::Omitted, TextCarriage::Carries];

    let mut tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = sink.finished();
    }

    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let walk = LanguageWalkSnapshot::default();
    let (bound, base_node) = prepare_supply_tree_plan(&snapshot, &mut dict);
    let cache = FileFactCache::new(Count::from(CatalogService.all().len()));
    let hosted = BTreeMap::new();
    let view_dict = fresh_words();

    let mut file_inputs = FileInputs::<_, NoFactSource, _, _, _> {
        catalog_words: &CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        ),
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
        reader_store: &reader_store,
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
        file_language: crate::scan::types::FileLanguage::Claimed(
            ryo_language::LanguageNumber::from(0_u32),
        ),
        demanded_catalog: RefCell::new(Vec::new()),
    };
    assert!(matches!(
        file_inputs.native_extent(0_u32.into()),
        NativeExtent::Own
    ));

    let paths = [SourcePath::from("src/tree.src")];
    let mut resources = FileResources::<NoFactSource, _> {
        dictionaries: &ryo_symbols::factory::new(Off),
        symbols: &mut dict,
        paths: &paths,
        absent,
        source: FileBytes::from(&b"foo"[..]),
        facts: None,
        file_words: None,
    };
    let runner = RunService::new(
        crate::scan::service_test::test_kernels(),
        StopsService::new(ryo_operators::FunctionItems::all(), Off),
        Off,
    );
    runner
        .run(
            ryo_programs::bound_plan(&bound),
            base_node,
            &mut buffers,
            &mut file_inputs,
            &mut resources,
        )
        .expect("non-certified SyntaxTree rule must read native tree without MissingInput");

    match ryo_operators::run::service::table(&buffers, base_node) {
        NodeTable::Materialized(tbl) => {
            let reader = ryo_operators::run::service::read(&mut buffers, &tbl);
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
) -> (
    impl ryo_tree::tree_read::interface::TreeReadServicePort,
    ryo_programs::BoundPrograms,
    ryo_operators::PlanNodeId,
) {
    // Tree with 2 own elements (positions 0, 1) plus 2 embedded expansion elements (positions 2, 3).
    let mut tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _root = sink.embed(
            0_u32.into(),
            ryo_tree::tree_read::types::EmbeddedText {
                text: "bar".into(),
                mapping: ryo_tree::tree_read::types::EmbeddedMapping::WholeHost,
            },
        );
        sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(1_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = sink.finished();
    }
    let sem_shape = snapshot
        .shape(Relation::SemanticSyntax)
        .expect("semantic-syntax shape")
        .clone();
    let col_ordinals: Vec<ColumnNumber> = (0_usize
        ..ryo_table::table::schema::Shape::as_ref(&sem_shape).len())
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(0_u32)))
        .collect();
    let mut logical = ryo_operators::prepare::service::logical_program();
    let src = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SemanticSyntax,
        slot: CatalogService.number_of(Relation::SemanticSyntax),
        form: TreeForm::Elements,
        columns: &col_ordinals,
    });
    ryo_operators::prepare::service::input(&mut logical, src, sem_shape);
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    let inputs_list = [src];
    let base_node = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs_list),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let plan = prepare.prepare(&logical, &[], dict).expect("prepare");
    let bound = ryo_programs::bound_programs(
        plan,
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Absent, InputSource::Absent],
        Vec::new(),
    );
    (tree, bound, base_node)
}

#[test]
fn absent_input_source_respects_embedded_expansions_for_semantic_syntax() {
    let (mut buffers, reader_store) = file_stores();
    let mut dict = fresh_words();
    let dictionaries = ryo_symbols::factory::new(Off);
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    let root_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"root"[..]));
    let tok_kind = dictionaries.intern(&mut dict, TextBytes::from(&b"ident"[..]));
    let kind_words = [
        CellWord::from(u64::from(u32::from(root_kind))),
        CellWord::from(u64::from(u32::from(tok_kind))),
    ];
    let text_kinds = [TextCarriage::Omitted, TextCarriage::Carries];
    let snapshot = CatalogSnapshot::capture(&CatalogService);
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
        FileFactCache::new(Count::from(CatalogService.all().len())),
        BTreeMap::new(),
        fresh_words(),
    );
    let mut file_inputs = FileInputs::<_, NoFactSource, _, _, _> {
        catalog_words: &CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        ),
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
        reader_store: &reader_store,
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
        file_language: crate::scan::types::FileLanguage::Claimed(
            ryo_language::LanguageNumber::from(0_u32),
        ),
        demanded_catalog: RefCell::new(Vec::new()),
    };
    assert!(matches!(
        file_inputs.native_extent(0_u32.into()),
        NativeExtent::Whole
    ));
    assert!(matches!(
        file_inputs.native_extent(1_u32.into()),
        NativeExtent::Own
    ));
    let paths = [SourcePath::from("src/macro.src")];
    let mut resources = FileResources::<NoFactSource, _> {
        dictionaries: &ryo_symbols::factory::new(Off),
        symbols: &mut dict,
        paths: &paths,
        absent,
        source: FileBytes::from(&b"foo"[..]),
        facts: None,
        file_words: None,
    };
    let runner = RunService::new(
        crate::scan::service_test::test_kernels(),
        StopsService::new(ryo_operators::FunctionItems::all(), Off),
        Off,
    );
    runner
        .run(
            ryo_programs::bound_plan(&bound),
            base_node,
            &mut buffers,
            &mut file_inputs,
            &mut resources,
        )
        .expect("SemanticSyntax with expansions runs cleanly");
    let NodeTable::Materialized(tbl) = ryo_operators::run::service::table(&buffers, base_node)
    else {
        panic!("expected 4 materialized SemanticSyntax rows");
    };
    let reader = ryo_operators::run::service::read(&mut buffers, &tbl);
    assert_eq!(reader.rows(), RowCount::from(4_usize));
}

/// Fake `FactSource` that narrows to 1 row on `Demand::Key` and writes 3 rows on whole demand.
struct KeySensitiveFacts<D> {
    dictionaries: D,
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> FactSource
    for KeySensitiveFacts<D>
{
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        let count = match demand {
            Demand::Key { .. } => 1_usize,
            Demand::Columns(_) | Demand::Exists => 3_usize,
        };
        for kind in CatalogService.kinds(relation) {
            let mut col = out.take();
            let val = match kind {
                CellKind::Symbol => {
                    let id = self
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

    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }

    fn notes(
        &mut self,
        _tree: &ryo_tree::tree_read::types::FileColumns,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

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
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let rel = Relation::Function;
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let mut file_words = fresh_words();
    let mut facts = KeySensitiveFacts {
        dictionaries: ryo_symbols::factory::new(Off),
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved =
        crate::scan::service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let cache = FileFactCache::<_>::new(Count::from(snapshot.all.len()));
    let view_dict = fresh_words();

    let mut inputs = FileInputs {
        catalog_words: &CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        ),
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
        reader_store: &reader_store,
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
        file_language: crate::scan::types::FileLanguage::Claimed(
            ryo_language::LanguageNumber::from(0_u32),
        ),
        demanded_catalog: RefCell::new(Vec::new()),
    };

    let keyed = Demand::Key {
        column: ColumnNumber::from(2_u32),
        key: CellWord::from(1_u64),
    };
    PlanInputs::fill(
        &mut inputs,
        0_u32.into(),
        &keyed,
        &mut buffers,
        &mut run_words,
    )
    .expect("lazy fill succeeds");
    let FactRows::Lent(table) = PlanInputs::facts(&inputs, 0_u32.into()) else {
        panic!("expected cached table");
    };
    assert_eq!(
        ryo_operators::run::service::read(&mut buffers, &table).rows(),
        RowCount::from(3_usize),
        "lazy OnceCell fill must use whole-relation demand, never caching key-narrowed rows"
    );
}

#[test]
fn lazy_fill_missing_claimed_provider_records_partial() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let rel = Relation::Function;
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let view_dict = fresh_words();
    let missing_cache = FileFactCache::<_>::new(Count::from(snapshot.all.len()));
    let mut missing_inputs = FileInputs::<_, NoFactSource, _, _, _> {
        catalog_words: &CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        ),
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
        reader_store: &reader_store,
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
        file_language: crate::scan::types::FileLanguage::Claimed(
            ryo_language::LanguageNumber::from(0_u32),
        ),
        demanded_catalog: RefCell::new(Vec::new()),
    };
    PlanInputs::fill(
        &mut missing_inputs,
        0_u32.into(),
        &Demand::Exists,
        &mut buffers,
        &mut run_words,
    )
    .expect("missing claimed provider returns Ok with PartialRead");
    assert_eq!(missing_cache.coverage(rel), RelationCoverage::Partial);
    assert_eq!(usize::from(missing_cache.partials_len()), 1_usize);
}

/// Fake `FactSource` that records the `Demand` it receives and populates only demanded columns
/// with real sentinel values (leaving unrequested non-node columns zeroed), proving that shared
/// tables are never under-filled when multiple rules read different column subsets.
struct ColumnAwareFacts<D> {
    dictionaries: D,
    /// Demands observed across `fill` calls.
    seen_demands: Vec<Demand>,
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> FactSource
    for ColumnAwareFacts<D>
{
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.seen_demands.push(demand.clone());
        let is_demanded = |idx: usize| match demand {
            Demand::Columns(cols) => cols
                .0
                .iter()
                .any(|col| usize::try_from(u32::from(*col)).ok() == Some(idx)),
            Demand::Exists | Demand::Key { .. } => false,
        };
        for (idx, kind) in CatalogService.kinds(relation).iter().enumerate() {
            let mut col = out.take();
            let val = if is_demanded(idx) {
                match kind {
                    CellKind::Symbol => {
                        let _sentinel = self
                            .dictionaries
                            .intern(words, TextBytes::from(&b"sentinel"[..]));
                        let id = self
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

    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }

    fn notes(
        &mut self,
        _tree: &ryo_tree::tree_read::types::FileColumns,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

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
) -> ryo_programs::BoundPrograms {
    let fn_shape = snapshot.shape(rel).expect("Function shape").clone();
    let calls = [
        OperatorCall::Base(RelationInput::from(0_u32)),
        OperatorCall::Base(RelationInput::from(1_u32)),
    ];
    let input_arrays = [
        [PlanInput::Tree(TreeInput {
            relation: RelationInput::from(0_u32),
            catalog: rel,
            slot: CatalogService.number_of(rel),
            form: TreeForm::Elements,
            columns: cols_rule_a,
        })],
        [PlanInput::Tree(TreeInput {
            relation: RelationInput::from(1_u32),
            catalog: rel,
            slot: CatalogService.number_of(rel),
            form: TreeForm::Elements,
            columns: cols_rule_b,
        })],
    ];
    let mut logical = ryo_operators::prepare::service::logical_program();
    for (idx, (call, inputs)) in calls.iter().zip(input_arrays.iter()).enumerate() {
        ryo_operators::prepare::service::input(&mut logical, inputs[0], fn_shape.clone());
        let node = ryo_operators::prepare::service::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
        ryo_operators::prepare::service::emit(
            &mut logical,
            ryo_operators::RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            node,
            ColumnNumber::from(0_u32),
        );
    }
    let mut prep_dict = fresh_words();
    let prepare = crate::scan::service_test::test_prepare();
    let plan = prepare
        .prepare(&logical, &[], &mut prep_dict)
        .expect("prepare");
    ryo_programs::bound_programs(
        plan,
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel), InputSource::Filled(rel)],
        Vec::new(),
    )
}

fn fill_two_rules_with_incoming(
    snapshot: &CatalogSnapshot,
    bound: &ryo_programs::BoundPrograms,
    incoming: &Demand,
    cols_rule_b: &[ColumnNumber],
) -> ([u64; 16], usize, Vec<Demand>) {
    let (mut buffers, reader_store) = file_stores();
    let mut run_words = fresh_words();
    let _reserved_zero = ryo_symbols::factory::new(Off)
        .intern(&mut run_words, TextBytes::from(&b"reserved_zero"[..]));
    let mut file_words = fresh_words();
    let mut facts = ColumnAwareFacts {
        dictionaries: ryo_symbols::factory::new(Off),
        seen_demands: Vec::new(),
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved =
        crate::scan::service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let (lang, tree, hosted, walk) = (
        LanguageName::from("test-lang".to_owned()),
        ryo_tree::trees::interface::TreesServicePort::empty(
            &crate::scan::service_test::fake_store::trees(Off),
        ),
        BTreeMap::new(),
        LanguageWalkSnapshot::default(),
    );
    let cache = FileFactCache::<_>::new(Count::from(snapshot.all.len()));
    let view_dict = fresh_words();
    let mut inputs = FileInputs {
        catalog_words: &CatalogWords::new(
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            crate::scan::service_test::fake_store::trees(Off)
                .lookup()
                .clone(),
        ),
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
        reader_store: &reader_store,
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
        file_language: crate::scan::types::FileLanguage::Claimed(
            ryo_language::LanguageNumber::from(0_u32),
        ),
        demanded_catalog: RefCell::new(Vec::new()),
    };
    PlanInputs::fill(
        &mut inputs,
        0_u32.into(),
        incoming,
        &mut buffers,
        &mut run_words,
    )
    .expect("rule A fill");
    let rule_b = Demand::Columns(ryo_operators::ColumnSet(
        cols_rule_b.to_vec().into_boxed_slice(),
    ));
    PlanInputs::fill(
        &mut inputs,
        1_u32.into(),
        &rule_b,
        &mut buffers,
        &mut run_words,
    )
    .expect("rule B reuses cached fill");
    let FactRows::Lent(table) = PlanInputs::facts(&inputs, 1_u32.into()) else {
        panic!("expected cached table");
    };
    let reader = ryo_operators::run::service::read(&mut buffers, &table);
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
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let rel = Relation::Function;
    let width = CatalogService.kinds(rel).len();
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

    let partial = Demand::Columns(ryo_operators::ColumnSet(
        cols_rule_a.clone().into_boxed_slice(),
    ));
    let full_cols: Box<[ColumnNumber]> = (0..width)
        .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)))
        .collect();
    let full = Demand::Columns(ryo_operators::ColumnSet(full_cols.clone()));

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
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut cache = FileFactCache::new(Count::from(1_usize));
    let relation = CatalogService.all()[0];
    cache.record_unavailable(relation);
    cache.record_lazy_failure(relation);
    let kit = instrumentation::recording::Recorder::default();
    super::service::FactCacheReset::new(kit.clone()).reset(
        &mut cache,
        &mut buffers,
        Count::from(3_usize),
    );
    assert_eq!(cache.partials_len(), Count::from(0_usize));
    assert_eq!(cache.coverage(relation), RelationCoverage::Complete);
    assert_eq!(cache.lazy_state(), LazyFillState::Clean);
    assert_eq!(cache.lazy_failed_snapshot(), Vec::<Relation>::new());
    assert!(cache.slot(Count::from(2_usize)).is_some());
    assert!(cache.slot(Count::from(3_usize)).is_none());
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
    ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default())
}

fn file_stores() -> (ryo_operators::FileBuffers<Store>, Store) {
    let factory = Store::default();
    let buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    (buffers, reader_store)
}
