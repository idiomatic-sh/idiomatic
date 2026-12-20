//! Unit tests for `file_relations`: catalog snapshot, engine classification, extent checks,
//! host tables, line counting, and named reads.
use super::interface::{
    FileRelationsServicePort, JobHostServicePort as _, NamedReadServicePort as _,
    RelationWriteServicePort as _,
};
use super::types::{
    EngineFillPartial, EngineFillRequest, EngineRelationKind, ExtentBounds, NamedReadBuffers,
    NamedReadContext, WordTranslationCache,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::concepts::catalog_snapshot::types::{CapturedShape, CatalogView};
use crate::scan::errors::{FileRefusal, ProviderFault};
use crate::scan::service_test;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{ExecutablePermission, FileBytes, FileRead, HostSource, InputReadFailure};
use instrumentation::Off;
use ryo_language::Demand;
use ryo_language::RenderOutcome;
use ryo_language::RenderRequest;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FileFactsServicePort as FactSource, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileColumn;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::types::FileColumns;

struct StaticHost {
    shapes: Vec<Shape>,
    fail_second: bool,
}

impl HostTablesServicePort for StaticHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    fn columns(
        &self,
        relation: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        if u32::from(relation) == 1_u32 && self.fail_second {
            return Err(FileRefusal::Project("bad host".to_owned().into()));
        }
        Ok(std::iter::once(std::iter::once(HostValue::Text(
            TextBytes::from(&b"hello"[..]),
        ))))
    }
}

struct TestOutput<'a, F, W>(&'a mut F, W);
impl<'a, F, W> From<(&'a mut F, W)> for TestOutput<'a, F, W> {
    fn from((source, out): (&'a mut F, W)) -> Self {
        Self(source, out)
    }
}

struct MockFacts {
    wrong_count: bool,
}

impl<T: TableFill> CatalogFillServicePort for TestOutput<'_, MockFacts, &mut T> {
    fn fill(self, _relation: Relation, _demand: &Demand, _words: &mut Dictionary) -> FactAnswer {
        let Self(_source, _out) = self;
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl<T: TableFill> NamedFillServicePort for TestOutput<'_, MockFacts, &mut [&mut T]> {
    fn named(
        self,
        _request: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        let Self(source, out) = self;
        if source.wrong_count {
            return ryo_language::connection::concepts::facts::types::NamedFillOutcomes::default();
        }
        for sink in out {
            let mut col = sink.take();
            col.push(CellWord::from(9_u64));
            sink.column(col);
        }
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes(vec![Ok(
            FileRows::Complete,
        )])
    }
}
impl FactSource for MockFacts {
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
fn line_counting_handles_empty_trailing_newline_and_final_line() {
    assert_eq!(
        relations().count_lines(FileBytes::from(&b""[..])),
        Count::from(0_usize)
    );
    assert_eq!(
        relations().count_lines(FileBytes::from(&b"a\n"[..])),
        Count::from(1_usize)
    );
    assert_eq!(
        relations().count_lines(FileBytes::from(&b"a\nb"[..])),
        Count::from(2_usize)
    );
}

#[test]
fn catalog_snapshot_discovers_all_five_engine_relations_and_shapes() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let mut kinds = Vec::new();
    for &rel in service_test::catalog(Off).all() {
        if let Some(kind) = CatalogView::from((&snapshot, rel)).engine_kind {
            let shape = CapturedShape::from((&snapshot, rel))
                .0
                .expect("captured shape");
            assert_ne!(Shape::as_ref(shape), []);
            kinds.push(kind);
        }
    }
    assert!(kinds.contains(&EngineRelationKind::File));
    assert!(kinds.contains(&EngineRelationKind::Executable));
    assert!(kinds.contains(&EngineRelationKind::Line));
    assert!(kinds.contains(&EngineRelationKind::LineCount));
    assert!(kinds.contains(&EngineRelationKind::ReadFailure));
}

#[test]
fn engine_relations_classify_and_fill_without_naming_variants() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let mut found = Vec::new();
    for &rel in service_test::catalog(Off).all() {
        if let Some(kind) = CatalogView::from((&snapshot, rel)).engine_kind {
            found.push((rel, kind));
        }
    }
    assert_eq!(found.len(), 5_usize);
    assert_eq!(
        relations().count_lines(FileBytes::from(&b""[..])),
        Count::from(0_usize)
    );
    assert_eq!(
        relations().count_lines(FileBytes::from(&b"a\nb"[..])),
        Count::from(2_usize)
    );
    assert_eq!(
        relations().count_lines(FileBytes::from(&b"a\nb\n"[..])),
        Count::from(2_usize)
    );

    let factory = Store::default();
    let mut buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let missing_err = InputReadFailure::from("gone".to_owned());

    for (rel, kind) in found {
        let missing_res = write(&relations(), &mut buffers.writes()).fill_engine_relation(
            &snapshot,
            EngineFillRequest {
                kind,
                relation: rel,
                file_id: FileId::from(3_u32),
                read: FileRead::Missing(&missing_err),
                executable: Err(&missing_err),
            },
            &mut dict,
        );
        let reader = buffers.as_ref().read(&missing_res.table);
        match kind {
            EngineRelationKind::ReadFailure => {
                assert_eq!(reader.rows(), RowCount::from(1_usize));
                assert!(matches!(missing_res.partial, EngineFillPartial::Whole));
            }
            EngineRelationKind::File
            | EngineRelationKind::Executable
            | EngineRelationKind::Line
            | EngineRelationKind::LineCount => {
                assert_eq!(reader.rows(), RowCount::from(0_usize));
                assert!(matches!(missing_res.partial, EngineFillPartial::Partial(_)));
            }
        }
        let present_res = write(&relations(), &mut buffers.writes()).fill_engine_relation(
            &snapshot,
            EngineFillRequest {
                kind,
                relation: rel,
                file_id: FileId::from(3_u32),
                read: FileRead::Available {
                    bytes: FileBytes::from(&b"one\ntwo"[..]),
                    executable: ExecutablePermission::Executable,
                },
                executable: Ok(ExecutablePermission::Executable),
            },
            &mut dict,
        );
        let present_reader = buffers.as_ref().read(&present_res.table);
        match kind {
            EngineRelationKind::ReadFailure => {
                assert_eq!(present_reader.rows(), RowCount::from(0_usize));
            }
            EngineRelationKind::Line => {
                assert_eq!(present_reader.rows(), RowCount::from(2_usize));
            }
            EngineRelationKind::File
            | EngineRelationKind::Executable
            | EngineRelationKind::LineCount => {
                assert_eq!(present_reader.rows(), RowCount::from(1_usize));
            }
        }
        assert!(matches!(present_res.partial, EngineFillPartial::Whole));
    }
}

#[test]
fn filesystem_line_handles_lf_crlf_missing_trailing_newline_blank_and_empty_files() {
    type ExpectedLine = (u64, u32, u32, &'static [u8]);
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let factory = Store::default();
    let mut buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let dict_service = service_test::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());

    let cases: &[(&[u8], &[ExpectedLine])] = &[
        (b"", &[]),
        (
            b"alpha\nbeta\n",
            &[(1, 0, 5, b"alpha"), (2, 6, 10, b"beta")],
        ),
        (
            b"alpha\r\nbeta\r\n",
            &[(1, 0, 5, b"alpha"), (2, 7, 11, b"beta")],
        ),
        (b"alpha\nbeta", &[(1, 0, 5, b"alpha"), (2, 6, 10, b"beta")]),
        (
            b"alpha\r\nbeta",
            &[(1, 0, 5, b"alpha"), (2, 7, 11, b"beta")],
        ),
        (b"\n", &[(1, 0, 0, b"")]),
        (b"\r\n", &[(1, 0, 0, b"")]),
        (
            b"a\n\nb\r\n",
            &[(1, 0, 1, b"a"), (2, 2, 2, b""), (3, 3, 4, b"b")],
        ),
        // Lone CR and trailing CR are preserved in the line body without splitting.
        (b"a\rb", &[(1, 0, 3, b"a\rb")]),
        (b"a\r", &[(1, 0, 2, b"a\r")]),
        // CR-CR-LF strips only the single CR belonging to the CRLF pair.
        (b"a\r\r\n", &[(1, 0, 2, b"a\r")]),
        // Non-UTF-8 byte 0xE9 is normalized lossily to U+FFFD while preserving raw byte span.
        (b"caf\xe9\n", &[(1, 0, 4, "caf\u{FFFD}".as_bytes())]),
        // UTF-8 BOM is valid UTF-8 and preserved intact at the start of line 1.
        (
            b"\xEF\xBB\xBFhello\n",
            &[(1, 0, 8, "\u{FEFF}hello".as_bytes())],
        ),
    ];

    for &(input, expected) in cases {
        let res = write(&relations(), &mut buffers.writes()).fill_engine_relation(
            &snapshot,
            EngineFillRequest {
                kind: EngineRelationKind::Line,
                relation: Relation::FilesystemLine,
                file_id: FileId::from(7_u32),
                read: FileRead::Available {
                    bytes: FileBytes::from(input),
                    executable: ExecutablePermission::NotExecutable,
                },
                executable: Ok(ExecutablePermission::NotExecutable),
            },
            &mut dict,
        );
        assert!(matches!(res.partial, EngineFillPartial::Whole));
        let reader = buffers.as_ref().read(&res.table);
        assert_eq!(reader.rows(), RowCount::from(expected.len()));
        for (row_idx, &(exp_line, exp_start, exp_end, exp_text)) in expected.iter().enumerate() {
            let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
            assert_eq!(u64::from(reader.cell(rn, ColumnNumber::from(0_u32))), 7_u64);
            assert_eq!(
                u64::from(reader.cell(rn, ColumnNumber::from(1_u32))),
                exp_line
            );
            let span_raw = u64::from(reader.cell(rn, ColumnNumber::from(2_u32)));
            let expected_span = (u64::from(exp_start) << 32_u32) | u64::from(exp_end);
            assert_eq!(span_raw, expected_span);
            let sym_raw = u32::try_from(u64::from(reader.cell(rn, ColumnNumber::from(3_u32))))
                .unwrap_or(u32::MAX);
            assert_eq!(
                <&[u8]>::from(dict_service.text(&dict, TextId::from(sym_raw))),
                exp_text
            );
        }
    }
}

#[test]
fn extent_validation_detects_all_four_provider_faults() {
    let factory = Store::default();
    let mut buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("node".to_owned()),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
    ]);
    let prepared = buffers.writes().prepare(&shape);
    let mut writer = buffers.writes().write(&prepared, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from((2_u64 << 32_u32) | 1_u64),
        CellWord::from((10_u64 << 32_u32) | 5_u64),
        CellWord::from(9_u64),
    ]);
    let table = writer.finish();
    let reader = buffers.as_ref().read(&table);
    let bounds = ExtentBounds {
        home: FileId::from(1_u32),
        elements: Count::from(4_usize),
        bytes: Count::from(8_usize),
    };
    let node_name = NameRef::literal("node");
    let span_name = NameRef::literal("span");
    let file_name = NameRef::literal("file");
    assert_eq!(
        relations().check_column_extent(
            CellKind::Node,
            node_name,
            std::iter::once(
                reader
                    .column(ColumnNumber::from(0_u32))
                    .at(RowNumber::from(0_u32))
            ),
            bounds
        ),
        Err(ProviderFault::NodeOfAnotherFile)
    );
    assert_eq!(
        relations().check_column_extent(
            CellKind::Span,
            span_name,
            std::iter::once(
                reader
                    .column(ColumnNumber::from(1_u32))
                    .at(RowNumber::from(0_u32))
            ),
            bounds
        ),
        Err(ProviderFault::SpanOutsideFile)
    );
    assert_eq!(
        relations().check_column_extent(
            CellKind::File,
            file_name,
            std::iter::once(
                reader
                    .column(ColumnNumber::from(2_u32))
                    .at(RowNumber::from(0_u32))
            ),
            bounds
        ),
        Err(ProviderFault::FileNotVisited)
    );

    let mut out_of_range = buffers.writes().write(&prepared, RowCount::from(1_usize));
    out_of_range.row(&[
        CellWord::from((1_u64 << 32_u32) | 0x0063_u64),
        CellWord::from(0_u64),
        CellWord::from(1_u64),
    ]);
    let oor_table = out_of_range.finish();
    let oor_reader = buffers.as_ref().read(&oor_table);
    assert_eq!(
        relations().check_column_extent(
            CellKind::Node,
            node_name,
            std::iter::once(
                oor_reader
                    .column(ColumnNumber::from(0_u32))
                    .at(RowNumber::from(0_u32))
            ),
            bounds
        ),
        Err(ProviderFault::NodeOutsideTable)
    );
}

#[test]
fn host_tables_and_named_reads_retain_per_source_outcomes() {
    let factory = Store::default();
    let mut buffers = service_test::runner(factory.worker(WorkerShare(Count::from(1_usize))), Off);
    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("word".to_owned()),
        kind: CellKind::Symbol,
    }]);
    let suppliers = [StaticHost {
        shapes: vec![shape.clone(), shape],
        fail_second: true,
    }];
    let good = HostSource {
        supplier: Count::from(0_usize),
        table: HostedNumber::from(0_u32),
    };
    let bad = HostSource {
        supplier: Count::from(0_usize),
        table: HostedNumber::from(1_u32),
    };
    let loaded = job(&relations(), &mut buffers.writes(), &suppliers)
        .fill_job_host_tables(&[good, bad], &mut dict);
    let good_table = loaded.get(&good).expect("good host").as_ref().expect("ok");
    let reader = buffers.as_ref().read(good_table);
    assert_eq!(reader.rows(), RowCount::from(1_usize));
    let bad_err = loaded
        .get(&bad)
        .expect("bad host")
        .as_ref()
        .expect_err("failing second host supplier must record an error");
    assert!(
        !bad_err.to_string().is_empty(),
        "host error message must be non-empty"
    );

    let mut named_dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let reserved = service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64));
    let mut cache = WordTranslationCache::default();
    let lang = LanguageName::from("mock-lang".to_owned());
    let ctx = NamedReadContext {
        language: &lang,
        schemas: &[&SCHEMA],
        bounds: ExtentBounds {
            home: FileId::from(1_u32),
            elements: Count::from(0_usize),
            bytes: Count::from(1_usize),
        },
    };
    let mut mismatch = MockFacts { wrong_count: true };
    let mut state = NamedReadBuffers {
        named_words: &mut named_dict,
        run_words: &mut dict,
        reserved: &reserved,
        named_cache: &mut cache,
    };
    let bad_len = named(&relations(), &mut buffers.writes(), &mut mismatch)
        .read_named_tables(&ctx, &mut state);
    assert!(
        bad_len
            .errors
            .iter()
            .any(|entry| entry.relation == RelationName::from("custom.rel".to_owned()))
    );

    let mut wrong_file = MockFacts { wrong_count: false };
    let faulted = named(&relations(), &mut buffers.writes(), &mut wrong_file)
        .read_named_tables(&ctx, &mut state);
    assert!(matches!(
        faulted
            .errors
            .iter()
            .find(|entry| entry.relation == RelationName::from("custom.rel".to_owned()))
            .map(|entry| &entry.value),
        Some(FileRefusal::Provider {
            fault: ProviderFault::FileNotVisited,
            ..
        })
    ));
}

fn relations() -> impl FileRelationsServicePort {
    super::factory::new(
        service_test::dictionaries(Off),
        service_test::fake_store::table(Off),
        Off,
    )
}
fn write<'a, R, W>(policy: &'a R, writes: &'a mut W) -> R::Write<'a, W>
where
    R: FileRelationsServicePort,
    W: WorkerWriteServicePort,
{
    R::Write::from((policy, writes))
}
fn job<'a, R, W, H>(policy: &'a R, writes: &'a mut W, suppliers: &'a [H]) -> R::Job<'a, W, H>
where
    R: FileRelationsServicePort,
    W: WorkerWriteServicePort,
    H: HostTablesServicePort,
{
    R::Job::from((policy, writes, suppliers))
}
fn named<'a, R, W>(
    policy: &'a R,
    writes: &'a mut W,
    facts: &'a mut MockFacts,
) -> R::Named<'a, W, MockFacts>
where
    R: FileRelationsServicePort,
    W: WorkerWriteServicePort,
{
    R::Named::from((policy, writes, facts))
}

static COLS: [FileColumn; 1] = [FileColumn {
    name: NameRef::literal("file"),
    kind: CellKind::File,
}];
static SCHEMA: FileRelation = FileRelation {
    name: NameRef::literal("custom.rel"),
    columns: &COLS,
};

fn check(service: &impl FileRelationsServicePort) {
    let shape = service.named_shape(&SCHEMA);
    assert_eq!(shape.as_ref().len(), SCHEMA.columns.len());
    assert_eq!(shape.as_ref()[0].kind, CellKind::File);
}
#[test]
fn named_shape_preserves_provider_columns() {
    check(&relations());
}
