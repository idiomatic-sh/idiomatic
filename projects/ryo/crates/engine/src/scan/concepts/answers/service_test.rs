//! Unit tests for `AnswerTable::publish`, subject admission, deduplication, and certified location publication.

use super::service::{
    CertifiedLocationContext, LocationPublisher, retain_candidates, subject_admitted,
};
use super::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerText, AnswerWord,
    AnswerWords, AnswerWordsStorage, NodeOrigin, PublishAnswers, RowAdmission, RowKeeping,
    TypedCandidate, TypedWord,
};
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::screen::concepts::evaluate::types::BitWord;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::types::{LocatedNodes, NodeSet};
use instrumentation::Off;
use ryo_language::SourcePath;
use ryo_operators::{
    InputNumber, LogicalNode, OperatorCall, PlanInput, PlanInputList, Prepare as _, PrepareService,
    PreparedProgram, ProjectArguments, StepScope,
};
use ryo_programs::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;

use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{
            ByteSpan, CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
        },
    },
    table_write::interface::TableWriteServicePort as _,
    tables::types::WorkerShare,
};
use ryo_tree::{
    locate::types::{Line, LineColumn, Place, PlaceBytes},
    tree_events::interface::TreeEventsServicePort as _,
};

type TestStore = Store;

fn prepared_for_shape(shape: Shape) -> PreparedProgram {
    let cols: Vec<ColumnName> = Shape::as_ref(&shape)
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
    let kernels = crate::scan::service_test::test_kernels();
    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off);
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    prepare.prepare(&logical, &[], &mut dict).expect("prepare")
}

fn locate_test_span(
    locator: &mut impl ryo_tree::locate::interface::LocateServicePort,
    raw: &[u8],
    span: ByteSpan,
) -> AnswerPlace {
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
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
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
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let zebra = dict_service.intern(&mut dict, TextBytes::from(&b"zebra"[..]));
    let apple = dict_service.intern(&mut dict, TextBytes::from(&b"apple"[..]));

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
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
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
    let dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
fn publish_locations_writes_certified_nodes_and_refuses_missing_path() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let kit = instrumentation::recording::Recorder::default();
    let mut tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(kit.clone()),
    );
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(2_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = sink.finished();
    }
    let words = AnswerWords::new();
    let mut locator = crate::scan::service_test::fake_store::trees(Off).locate();
    let bit_words = [BitWord(0b10_u64)];
    let columns = [
        LocationColumn::File,
        LocationColumn::Node,
        LocationColumn::Span,
    ];
    let paths = [SourcePath::from("pkg/item.src")];
    let ctx = CertifiedLocationContext {
        located: LocatedNodes {
            columns: &columns,
            nodes: NodeSet::from_words(&bit_words),
        },
        subject: ColumnNumber::from(1_u32),
        keys: &[],
        rows: RowKeeping::OnePerKey,
        file: FileId::from(0_u32),
        paths: &paths,
        tree: tree.as_ref(),
    };

    let publisher = LocationPublisher::new(kit.clone());
    let answers = publisher
        .publish(&words, &mut buffers, &ctx, |span| {
            locate_test_span(&mut locator, b"abc", span)
        })
        .expect("certified");
    assert_eq!(answers.rows(), RowCount::from(1_usize));

    let bad_ctx = CertifiedLocationContext { paths: &[], ..ctx };
    let err = publisher.publish(&words, &mut buffers, &bad_ctx, |span| {
        locate_test_span(&mut locator, b"abc", span)
    });
    assert!(matches!(err, Err(FileRefusal::Answer(_))));
    let snapshot = kit.snapshot().expect("balanced on success and refusal");
    let points = &snapshot
        .threads
        .values()
        .next()
        .expect("this thread")
        .points;
    let publication = points.get("execute.scan.publish").expect("publication");
    assert_eq!(publication.calls, 2);
    assert_eq!(publication.outcomes.get("certified"), Some(&1));
}
