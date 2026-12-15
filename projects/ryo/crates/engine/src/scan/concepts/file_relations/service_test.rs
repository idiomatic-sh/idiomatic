//! Unit tests for `file_relations`: catalog snapshot, engine classification, extent checks,
//! host tables, line counting, and named reads.

use super::interface::HostTables;
use super::service::{check_column_extent, count_lines};
use super::types::{
    CatalogSnapshot, EngineFillRequest, EngineRelationKind, ExtentBounds, NamedReadBuffers,
    NamedReadContext, WordTranslationCache,
};
use crate::scan::errors::{FileRefusal, ProviderFault};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{ExecutablePermission, FileBytes, FileRead, HostSource, InputReadFailure};
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FactSource, FileColumn, FileCompleteness, FileRelation,
    FileRows, FillCompleteness, NamedRequest, RenderOutcome, RenderRequest, SyntaxCompleteness,
    WalkError,
};
use ryo_operators::HostedNumber;
use ryo_relations::{
    CatalogService,
    catalog::interface::Catalog as _,
    catalog::types::Relation,
    cells::types::FileId,
    description::types::{LanguageName, RelationName},
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    table_write::interface::TableWriteServicePort as _,
    tables::types::WorkerShare,
};

struct StaticHost {
    shapes: Vec<Shape>,
    fail_second: bool,
}

impl HostTables for StaticHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    fn columns(
        &self,
        relation: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = crate::HostValue<'_>>>,
        FileRefusal,
    > {
        if u32::from(relation) == 1_u32 && self.fail_second {
            return Err(FileRefusal::Project("bad host".to_owned().into()));
        }
        Ok(std::iter::once(std::iter::once(crate::HostValue::Text(
            TextBytes::from(&b"hello"[..]),
        ))))
    }
}

struct MockFacts {
    wrong_count: bool,
}

impl FactSource for MockFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        _relation: Relation,
        _demand: &Demand,
        _words: &mut Dictionary,
        _out: &mut dyn TableFill,
    ) -> FactAnswer {
        FactAnswer::Answered(ryo_language::FillExtent::Whole)
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        if self.wrong_count {
            return Vec::new();
        }
        for sink in out {
            let mut col = sink.take();
            col.push(CellWord::from(9_u64));
            sink.column(col);
        }
        vec![Ok(FileRows::Complete)]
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
fn line_counting_handles_empty_trailing_newline_and_final_line() {
    assert_eq!(count_lines(FileBytes::from(&b""[..])), Count::from(0_usize));
    assert_eq!(
        count_lines(FileBytes::from(&b"a\n"[..])),
        Count::from(1_usize)
    );
    assert_eq!(
        count_lines(FileBytes::from(&b"a\nb"[..])),
        Count::from(2_usize)
    );
}

#[test]
fn catalog_snapshot_discovers_all_five_engine_relations_and_shapes() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let mut kinds = Vec::new();
    for &rel in CatalogService.all() {
        if let Some(kind) = snapshot.engine_kind(rel) {
            let shape = snapshot.shape(rel).expect("captured shape");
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
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let mut found = Vec::new();
    for &rel in CatalogService.all() {
        if let Some(kind) = snapshot.engine_kind(rel) {
            found.push((rel, kind));
        }
    }
    assert_eq!(found.len(), 5_usize);
    assert_eq!(count_lines(FileBytes::from(&b""[..])), Count::from(0_usize));
    assert_eq!(
        count_lines(FileBytes::from(&b"a\nb"[..])),
        Count::from(2_usize)
    );
    assert_eq!(
        count_lines(FileBytes::from(&b"a\nb\n"[..])),
        Count::from(2_usize)
    );

    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let missing_err = InputReadFailure::from("gone".to_owned());

    for (rel, kind) in found {
        let missing_res = super::service::RelationWords::new(
            ryo_symbols::factory::new(instrumentation::Off),
            crate::scan::service_test::fake_store::table(instrumentation::Off),
        )
        .fill_engine_relation(
            &snapshot,
            EngineFillRequest {
                kind,
                relation: rel,
                file_id: FileId::from(3_u32),
                read: FileRead::Missing(&missing_err),
                executable: Err(&missing_err),
            },
            &mut buffers,
            &mut dict,
        );
        let reader = ryo_operators::run::service::read(&mut buffers, &missing_res.table);
        match kind {
            EngineRelationKind::ReadFailure => {
                assert_eq!(reader.rows(), RowCount::from(1_usize));
                assert!(missing_res.partial.is_none());
            }
            EngineRelationKind::File
            | EngineRelationKind::Executable
            | EngineRelationKind::Line
            | EngineRelationKind::LineCount => {
                assert_eq!(reader.rows(), RowCount::from(0_usize));
                assert!(missing_res.partial.is_some());
            }
        }
        let present_res = super::service::RelationWords::new(
            ryo_symbols::factory::new(instrumentation::Off),
            crate::scan::service_test::fake_store::table(instrumentation::Off),
        )
        .fill_engine_relation(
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
            &mut buffers,
            &mut dict,
        );
        let present_reader = ryo_operators::run::service::read(&mut buffers, &present_res.table);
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
        assert!(present_res.partial.is_none());
    }
}

#[test]
fn filesystem_line_handles_lf_crlf_missing_trailing_newline_blank_and_empty_files() {
    type ExpectedLine = (u64, u32, u32, &'static [u8]);
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let dict_service = ryo_symbols::factory::new(instrumentation::Off);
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
        let res = super::service::RelationWords::new(
            ryo_symbols::factory::new(instrumentation::Off),
            crate::scan::service_test::fake_store::table(instrumentation::Off),
        )
        .fill_engine_relation(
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
            &mut buffers,
            &mut dict,
        );
        assert!(res.partial.is_none());
        let reader = ryo_operators::run::service::read(&mut buffers, &res.table);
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
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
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
    let prepared = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut writer =
        ryo_operators::run::service::write(&mut buffers, &prepared, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from((2_u64 << 32_u32) | 1_u64),
        CellWord::from((10_u64 << 32_u32) | 5_u64),
        CellWord::from(9_u64),
    ]);
    let table = writer.finish();
    let reader = ryo_operators::run::service::read(&mut buffers, &table);
    let bounds = ExtentBounds {
        home: FileId::from(1_u32),
        elements: Count::from(4_usize),
        bytes: Count::from(8_usize),
    };
    let node_name = ryo_relations::catalog::service::name_ref_literal(b"node");
    let span_name = ryo_relations::catalog::service::name_ref_literal(b"span");
    let file_name = ryo_relations::catalog::service::name_ref_literal(b"file");
    assert_eq!(
        check_column_extent(
            CellKind::Node,
            node_name,
            &reader,
            ColumnNumber::from(0_u32),
            bounds
        ),
        Some(ProviderFault::NodeOfAnotherFile)
    );
    assert_eq!(
        check_column_extent(
            CellKind::Span,
            span_name,
            &reader,
            ColumnNumber::from(1_u32),
            bounds
        ),
        Some(ProviderFault::SpanOutsideFile)
    );
    assert_eq!(
        check_column_extent(
            CellKind::File,
            file_name,
            &reader,
            ColumnNumber::from(2_u32),
            bounds
        ),
        Some(ProviderFault::FileNotVisited)
    );

    let mut out_of_range =
        ryo_operators::run::service::write(&mut buffers, &prepared, RowCount::from(1_usize));
    out_of_range.row(&[
        CellWord::from((1_u64 << 32_u32) | 0x0063_u64),
        CellWord::from(0_u64),
        CellWord::from(1_u64),
    ]);
    let oor_table = out_of_range.finish();
    let oor_reader = ryo_operators::run::service::read(&mut buffers, &oor_table);
    assert_eq!(
        check_column_extent(
            CellKind::Node,
            node_name,
            &oor_reader,
            ColumnNumber::from(0_u32),
            bounds
        ),
        Some(ProviderFault::NodeOutsideTable)
    );
}

#[test]
fn host_tables_and_named_reads_retain_per_source_outcomes() {
    static COLS: [FileColumn; 1] = [FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"file"),
        kind: CellKind::File,
    }];
    static SCHEMA: FileRelation = FileRelation {
        name: ryo_relations::catalog::service::name_ref_literal(b"custom.rel"),
        columns: &COLS,
    };
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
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
    let loaded = super::service::RelationWords::new(
        ryo_symbols::factory::new(instrumentation::Off),
        crate::scan::service_test::fake_store::table(instrumentation::Off),
    )
    .fill_job_host_tables(&[good, bad], &suppliers, &mut buffers, &mut dict);
    let good_table = loaded.get(&good).expect("good host").as_ref().expect("ok");
    let reader = ryo_operators::run::service::read(&mut buffers, good_table);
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

    let mut named_dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let reserved = crate::scan::service_test::fake_store::table(instrumentation::Off)
        .reserved_words(CellWord::from(0_u64));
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
        buffers: &mut buffers,
    };
    let bad_len = super::service::RelationWords::new(
        ryo_symbols::factory::new(instrumentation::Off),
        crate::scan::service_test::fake_store::table(instrumentation::Off),
    )
    .read_named_tables(&mut mismatch, &ctx, &mut state);
    assert!(
        bad_len
            .errors
            .iter()
            .any(|entry| entry.relation == RelationName::from("custom.rel".to_owned()))
    );

    let mut wrong_file = MockFacts { wrong_count: false };
    let faulted = super::service::RelationWords::new(
        ryo_symbols::factory::new(instrumentation::Off),
        crate::scan::service_test::fake_store::table(instrumentation::Off),
    )
    .read_named_tables(&mut wrong_file, &ctx, &mut state);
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
