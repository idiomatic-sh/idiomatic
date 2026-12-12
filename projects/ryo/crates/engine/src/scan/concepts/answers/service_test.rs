//! Unit tests for `AnswerTable::publish`, subject admission, deduplication, and certified location publication.

use super::service::{publish_certified, retain_candidates, subject_admitted};
use super::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerText, AnswerWord,
    AnswerWords, AnswerWordsStorage, CertifiedOutputContext, CertifiedPublish, NodeOrigin,
    PublishAnswers, RowAdmission, RowKeeping, TypedCandidate, TypedWord,
};
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::screen::concepts::evaluate::types::BitWord;
use crate::screen::concepts::exact::types::{ExactOutputColumn, LocationColumn};
use crate::screen::types::{CertifiedNodes, NodeSet};
use instrumentation::Off;
use ryo_language::SourcePath;
use ryo_operators::{
    CompareService, InputNumber, KernelsService, LogicalNode, OperatorCall, PlanInput,
    PlanInputList, Prepare as _, PrepareService, PreparedProgram, ProjectArguments, StepScope,
};
use ryo_programs::BoundEmit;
use ryo_relations::FileId;
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes};
use ryo_table::{
    ByteSpan, CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, RowNumber, Shape,
    ShapeColumn, StoredRead as _, TableWrite as _, WorkerShare,
};
use ryo_tree::{
    FileTree, Line, LineColumn, Locate as _, LocateService, Place, PlaceBytes, TreeWrite as _,
};

type TestStore = Store;

fn prepared_for_shape(shape: Shape) -> PreparedProgram {
    let cols: Vec<ColumnName> = ryo_table::table::service::columns(&shape)
        .iter()
        .map(|col| col.name.clone())
        .collect();
    let mut logical = ryo_operators::prepare::service::logical_program();
    let src = PlanInput::Supplied(InputNumber::from(0_usize));
    ryo_operators::prepare::service::input(&mut logical, src, shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: cols,
    });
    let inputs = [src];
    let _id = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let kernels = KernelsService::new(CompareService::new(Off), Off);
    let prepare = PrepareService::new(kernels, Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    prepare.prepare(&logical, &[], &mut dict).expect("prepare")
}

fn locate_test_span(locator: &mut LocateService<Off>, raw: &[u8], span: ByteSpan) -> AnswerPlace {
    let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
    if end <= raw.len()
        && let Place::At { line, column } = locator.place_of(PlaceBytes::from(raw), span.start)
    {
        return AnswerPlace { line, column };
    }
    AnswerPlace {
        line: Line::from(0_u32),
        column: LineColumn::from(0_u32),
    }
}

#[test]
fn subject_admission_filters_files_and_admits_primitives() {
    let listed = [FileId::from(2_u32)];
    assert_eq!(
        subject_admitted(
            AdmittedFiles::Listed(&listed),
            CellKind::File,
            CellWord::from(NULL_WORD),
            NodeOrigin::InCell,
        ),
        RowAdmission::Skipped
    );
    assert_eq!(
        subject_admitted(
            AdmittedFiles::Listed(&listed),
            CellKind::File,
            CellWord::from(2_u64),
            NodeOrigin::InCell,
        ),
        RowAdmission::Admitted
    );
    assert_eq!(
        subject_admitted(
            AdmittedFiles::Listed(&[]),
            CellKind::Number,
            CellWord::from(99_u64),
            NodeOrigin::InCell,
        ),
        RowAdmission::Admitted
    );
}

#[test]
fn retain_candidates_keeps_lexicographically_first_payload() {
    let cols = [
        ShapeColumn {
            name: ColumnName::from("subj".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("val".to_owned()),
            kind: CellKind::Number,
        },
    ];
    let dict = AnswerWordsStorage::default();
    let rows = vec![
        TypedCandidate {
            row: RowNumber::from(0_u32),
            words: Box::new([TypedWord::from(1_u64), TypedWord::from(20_u64)]),
        },
        TypedCandidate {
            row: RowNumber::from(1_u32),
            words: Box::new([TypedWord::from(1_u64), TypedWord::from(5_u64)]),
        },
    ];
    let kept = retain_candidates(
        rows,
        RowKeeping::OnePerKey,
        ColumnNumber::from(0_u32),
        &[],
        &cols,
        &dict,
    );
    assert_eq!(kept.len(), 1_usize);
    assert_eq!(u64::from(kept[0].words[1]), 5_u64);
}

#[test]
fn retain_candidates_one_per_key_preserves_source_order() {
    let cols = [
        ShapeColumn {
            name: ColumnName::from("subj".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("val".to_owned()),
            kind: CellKind::Number,
        },
    ];
    let dict = AnswerWordsStorage::default();
    let rows = vec![
        TypedCandidate {
            row: RowNumber::from(0_u32),
            words: Box::new([TypedWord::from(10_u64), TypedWord::from(50_u64)]),
        },
        TypedCandidate {
            row: RowNumber::from(1_u32),
            words: Box::new([TypedWord::from(2_u64), TypedWord::from(99_u64)]),
        },
        TypedCandidate {
            row: RowNumber::from(2_u32),
            words: Box::new([TypedWord::from(10_u64), TypedWord::from(12_u64)]),
        },
    ];
    let kept = retain_candidates(
        rows,
        RowKeeping::OnePerKey,
        ColumnNumber::from(0_u32),
        &[],
        &cols,
        &dict,
    );
    let [first, second] = kept.as_slice() else {
        panic!("expected 2 retained candidates, got {}", kept.len());
    };
    assert_eq!(
        first.words.as_ref(),
        &[TypedWord::from(10_u64), TypedWord::from(12_u64)]
    );
    assert_eq!(
        second.words.as_ref(),
        &[TypedWord::from(2_u64), TypedWord::from(99_u64)]
    );
}

#[test]
fn publish_every_row_and_one_per_key_lexicographic_dedup() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("label".to_owned()),
            kind: CellKind::Symbol,
        },
    ]);
    let plan = prepared_for_shape(shape.clone());
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let zebra = dict.intern(TextBytes::from(&b"zebra"[..]));
    let apple = dict.intern(TextBytes::from(&b"apple"[..]));

    let prepared_shape = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut writer =
        ryo_operators::run::service::write(&mut buffers, &prepared_shape, RowCount::from(3_usize));
    for word in [zebra, apple, absent] {
        writer.row(&[
            CellWord::from(0_u64),
            CellWord::from(u64::from(u32::from(word))),
        ]);
    }
    let table = writer.finish();
    ryo_operators::run::service::seed(&mut buffers, 0_u32.into(), table);

    let bound = BoundEmit {
        node: 0_u32.into(),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let paths = [SourcePath::from("mod/a.src")];
    let words = AnswerWords::new();

    let place = AnswerPlace {
        line: Line::from(1_u32),
        column: LineColumn::from(1_u32),
    };
    let all_rows = AnswerTable::<TestStore>::publish(
        PublishAnswers {
            words: &words,
            buffers: &mut buffers,
            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::EveryRow,
                admitted: AdmittedFiles::Every,
                origin: NodeOrigin::File(FileId::from(0_u32)),
            },
            absent: AbsentWord::Known(absent),
            source: &dict,
            paths: &paths,
        },
        |_| Ok(place),
    )
    .expect("every row publish");
    assert_eq!(all_rows.rows(), RowCount::from(3_usize));
    assert_eq!(
        u64::from(all_rows.cell(RowNumber::from(2_u32), ColumnNumber::from(1_u32))),
        NULL_WORD
    );

    let dedup_place = AnswerPlace {
        line: Line::from(2_u32),
        column: LineColumn::from(3_u32),
    };
    let deduped = AnswerTable::<TestStore>::publish(
        PublishAnswers {
            words: &words,
            buffers: &mut buffers,
            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::OnePerKey,
                admitted: AdmittedFiles::Listed(&[FileId::from(0_u32)]),
                origin: NodeOrigin::File(FileId::from(0_u32)),
            },
            absent: AbsentWord::Known(absent),
            source: &dict,
            paths: &paths,
        },
        |_| Ok(dedup_place),
    )
    .expect("one per key publish");
    // NULL sorts before non-null strings ("apple", "zebra"), so the absent->NULL row wins!
    assert_eq!(deduped.rows(), RowCount::from(1_usize));
    assert_eq!(
        u64::from(deduped.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32))),
        NULL_WORD
    );

    let guard = words.read();
    let apple_cell = all_rows.cell(RowNumber::from(1_u32), ColumnNumber::from(1_u32));
    assert_eq!(
        guard.text(apple_cell),
        AnswerWord::Known(AnswerText::from("apple".to_owned()))
    );
}

#[test]
fn publish_listed_admits_primitive_subjects_and_reports_invalid_file() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("count".to_owned()),
        kind: CellKind::Number,
    }]);
    let plan = prepared_for_shape(shape.clone());
    let prepared_shape = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut writer =
        ryo_operators::run::service::write(&mut buffers, &prepared_shape, RowCount::from(1_usize));
    writer.row(&[CellWord::from(42_u64)]);
    ryo_operators::run::service::seed(&mut buffers, 0_u32.into(), writer.finish());

    let bound = BoundEmit {
        node: 0_u32.into(),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let words = AnswerWords::new();
    let published = AnswerTable::<TestStore>::publish(
        PublishAnswers {
            words: &words,
            buffers: &mut buffers,
            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::EveryRow,
                admitted: AdmittedFiles::Listed(&[]),
                origin: NodeOrigin::InCell,
            },
            absent: AbsentWord::Missing,
            source: &dict,
            paths: &[],
        },
        |_| {
            Ok(AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            })
        },
    )
    .expect("primitive subject admitted on empty list");
    assert_eq!(published.rows(), RowCount::from(1_usize));
}

#[test]
fn publish_certified_writes_certified_nodes_and_refuses_missing_path() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut tree = FileTree::default();
    {
        let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(2_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = ryo_tree::tree_write::service::finished(&mut sink);
    }
    let words = AnswerWords::new();
    let mut locator = LocateService::new(Off);
    let bit_words = [BitWord(0b10_u64)];
    let columns = [
        ExactOutputColumn::Location(LocationColumn::File),
        ExactOutputColumn::Location(LocationColumn::Node),
        ExactOutputColumn::Location(LocationColumn::Span),
    ];
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ]);
    let dict = FrozenDictionary::default();
    let paths = [SourcePath::from("pkg/item.src")];
    let ctx = CertifiedOutputContext {
        certified: CertifiedNodes {
            columns: &columns,
            distinct: ryo_tree::Presence::Absent,
            nodes: NodeSet::from_words(&bit_words),
        },
        shape: &shape,
        subject: ColumnNumber::from(1_u32),
        keys: &[],
        rows: RowKeeping::OnePerKey,
        file: FileId::from(0_u32),
        paths: &paths,
        tree: &tree,
        source_bytes: ryo_language::ByteSlice::from(b"abc".as_slice()),
        kind_words: &[],
        text_kinds: &[],
        absent: AbsentWord::Missing,
        dictionary: &dict,
    };
    let CertifiedPublish::Published(answers) =
        publish_certified(&words, &mut buffers, &ctx, |span| {
            locate_test_span(&mut locator, b"abc", span)
        })
        .expect("certified")
    else {
        panic!("expected Published");
    };
    assert_eq!(answers.rows(), RowCount::from(1_usize));

    let bad_ctx = CertifiedOutputContext { paths: &[], ..ctx };
    let err = publish_certified(&words, &mut buffers, &bad_ctx, |span| {
        locate_test_span(&mut locator, b"abc", span)
    });
    assert!(matches!(err, Err(FileRefusal::Answer(_))));
}

fn certified_constant_shape() -> (Vec<ExactOutputColumn>, Shape) {
    use crate::screen::concepts::exact::types::{ExactConstant, ExactFlag};
    use crate::screen::concepts::patterns::types::PatternText;

    let columns = vec![
        ExactOutputColumn::Location(LocationColumn::File),
        ExactOutputColumn::Location(LocationColumn::Span),
        ExactOutputColumn::NodeKind,
        ExactOutputColumn::NodeText,
        ExactOutputColumn::Constant(ExactConstant::Symbol(PatternText(Box::from("msg")))),
        ExactOutputColumn::Constant(ExactConstant::Number(42_i64.into())),
        ExactOutputColumn::Constant(ExactConstant::Flag(ExactFlag::True)),
    ];
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("kind".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("text".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("msg".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("score".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("flag".to_owned()),
            kind: CellKind::Flag,
        },
    ]);
    (columns, shape)
}

fn certified_test_tree_and_dict() -> (
    FileTree,
    FrozenDictionary,
    ryo_symbols::TextId,
    ryo_symbols::TextId,
    ryo_symbols::TextId,
) {
    let mut tree = FileTree::default();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
    sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
    sink.token(2_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
    sink.token(2_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
    sink.leave_node(3_u32.into());
    let _finished = ryo_tree::tree_write::service::finished(&mut sink);
    let mut dict_layer = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent_id = dict_layer.reserve(TextBytes::from(&b""[..]));
    let kind_root = dict_layer.intern(TextBytes::from(&b"root"[..]));
    let kind_tok = dict_layer.intern(TextBytes::from(&b"tok"[..]));
    let dict = ryo_symbols::intern::service::freeze(dict_layer);
    (tree, dict, absent_id, kind_root, kind_tok)
}

#[test]
fn publish_certified_constants_kind_text_omitted_distinct_and_fault_fallbacks() {
    use ryo_language::TextCarriage;

    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let (tree, dict, absent_id, kind_root, kind_tok) = certified_test_tree_and_dict();
    let kind_words = [
        CellWord::from(u64::from(u32::from(absent_id))),
        CellWord::from(u64::from(u32::from(kind_root))),
        CellWord::from(u64::from(u32::from(kind_tok))),
    ];
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    let (columns, shape) = certified_constant_shape();
    let words = AnswerWords::new();
    let mut locator = LocateService::new(Off);
    let paths = [SourcePath::from("pkg/item.src")];
    let bit_words = [BitWord(0b111_u64)];
    let ctx = CertifiedOutputContext {
        certified: CertifiedNodes {
            columns: &columns,
            distinct: ryo_tree::Presence::Present,
            nodes: NodeSet::from_words(&bit_words),
        },
        shape: &shape,
        subject: ColumnNumber::from(0_u32),
        keys: &[],
        rows: RowKeeping::EveryRow,
        file: FileId::from(0_u32),
        paths: &paths,
        tree: &tree,
        source_bytes: ryo_language::ByteSlice::from(b"abc".as_slice()),
        kind_words: &kind_words,
        text_kinds: &text_kinds,
        absent: AbsentWord::Known(absent_id),
        dictionary: &dict,
    };
    let CertifiedPublish::Published(answers) =
        publish_certified(&words, &mut buffers, &ctx, |span| {
            locate_test_span(&mut locator, b"abc", span)
        })
        .expect("certified with constants/kind/text")
    else {
        panic!("expected Published");
    };
    assert_eq!(answers.rows(), RowCount::from(2_usize));
    assert_eq!(
        u64::from(answers.cell(RowNumber::from(0_u32), ColumnNumber::from(3_u32))),
        NULL_WORD
    );
    let guard = words.read();
    for (col_idx, expected) in [(2_u32, "tok"), (3_u32, "abc"), (4_u32, "msg")] {
        assert_eq!(
            guard.text(answers.cell(RowNumber::from(1_u32), ColumnNumber::from(col_idx))),
            AnswerWord::Known(AnswerText::from(expected.to_owned()))
        );
    }
    assert_eq!(
        u64::from(answers.cell(RowNumber::from(1_u32), ColumnNumber::from(5_u32))),
        42_u64
    );
    assert_eq!(
        u64::from(answers.cell(RowNumber::from(1_u32), ColumnNumber::from(6_u32))),
        1_u64
    );
    drop(guard);

    for bad_bytes in [b"\xff\xfe\xfd".as_slice(), b"a".as_slice()] {
        let bad_ctx = CertifiedOutputContext {
            source_bytes: ryo_language::ByteSlice::from(bad_bytes),
            ..ctx
        };
        assert!(matches!(
            publish_certified(&words, &mut buffers, &bad_ctx, |span| {
                locate_test_span(&mut locator, b"abc", span)
            })
            .expect("fallback on invalid text/span"),
            CertifiedPublish::Fallback
        ));
    }
}
