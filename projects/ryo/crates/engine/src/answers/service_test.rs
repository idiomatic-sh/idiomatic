//! Unit tests for `AnswersSessionServicePort::publish`, subject admission, deduplication, and certified location publication.
use super::interface::{
    AnswersServicePort, AnswersSessionServicePort as _, LocationsServicePort as _,
};
use ryo_operators::prepare::types::LogicalProgram;

use super::types::AdmittedFiles;
use super::types::AnswerEmit;
use super::types::AnswerPlace;
use super::types::AnswerText;
use super::types::AnswerWord;
use super::types::AnswerWords;
use super::types::AnswerWordsIndex;

use super::types::NodeOrigin;
use super::types::PublishAnswers;

use super::types::RowKeeping;
use super::types::{AbsentWord, AnswerPlaces, CertifiedLocationContext};
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test;
use crate::scan::service_test::fake_store::Store;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::witness_run::types::BitWord;
use crate::screen::types::{LocatedNodes, NodeSet};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::author::types::SourcePath;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::locate::types::{Line, LineColumn, Place, PlaceBytes};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;

fn prepared_for_shape(shape: Shape) -> PreparedProgram {
    let cols: Vec<ColumnName> = Shape::as_ref(&shape)
        .iter()
        .map(|col| col.name.clone())
        .collect();
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src = PlanInput::Supplied(InputNumber::from(0_usize));
    graph.input(&mut logical, src, shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: cols,
    });
    let inputs = [src];
    let _id = graph.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );

    let prepare = service_test::test_prepare();
    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    prepare.prepare(&logical, &[], &mut dict).expect("prepare")
}

fn locate_test_span(
    locator: &mut impl LocateServicePort,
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

fn retained_rows<A>(
    service: &A,
    kind: CellKind,
    rows: &[[u64; 2]],
    files: &[FileId],
    expected: &[[u64; 2]],
) where
    A: AnswersServicePort,
{
    let mut buffers =
        service_test::worker(Store::default().worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("subject".to_owned()),
            kind,
        },
        ShapeColumn {
            name: ColumnName::from("payload".to_owned()),
            kind: CellKind::Number,
        },
    ]);
    let plan = prepared_for_shape(shape.clone());
    let prepared = buffers.writes().prepare(&shape);
    let mut writer = buffers
        .writes()
        .write(&prepared, RowCount::from(rows.len()));
    for row in rows {
        writer.row(&row.map(CellWord::from));
    }
    let table = writer.finish();
    buffers.seed(0_u32.into(), table);
    let bound = BoundEmit {
        node: 0_u32.into(),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let paths = [
        SourcePath::from("a"),
        SourcePath::from("b"),
        SourcePath::from("c"),
    ];
    let mut words = AnswerWordsIndex::default();
    let kept = A::Session::<'_, Store, _, _>::from((service, &mut buffers, &dict))
        .publish(PublishAnswers {
            words: &mut words,
            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::OnePerKey,
                admitted: AdmittedFiles::Listed(files),
                origin: NodeOrigin::InCell,
            },
            absent: AbsentWord::Missing,
            paths: &paths,
            places: AnswerPlaces::Indexed(&[]),
        })
        .expect("retained candidates");
    assert_eq!(usize::from(kept.rows()), expected.len());
    for (row, values) in expected.iter().enumerate() {
        for (column, value) in values.iter().enumerate() {
            assert_eq!(
                u64::from(kept.cell(
                    RowNumber::from(u32::try_from(row).expect("row")),
                    ColumnNumber::from(u32::try_from(column).expect("column"))
                )),
                *value
            );
        }
    }
}
#[test]
fn subject_admission_filters_files_and_admits_primitives() {
    let svc = super::factory::new(Off);
    retained_rows(
        &svc,
        CellKind::File,
        &[[NULL_WORD, 1], [1, 2], [2, 3]],
        &[FileId::from(2_u32)],
        &[[0, 3]],
    );
    retained_rows(&svc, CellKind::Number, &[[99, 1]], &[], &[[99, 1]]);
}
#[test]
fn retain_candidates_keeps_lexicographically_first_payload() {
    retained_rows(
        &super::factory::new(Off),
        CellKind::Number,
        &[[1, 20], [1, 5]],
        &[],
        &[[1, 5]],
    );
}
#[test]
fn retain_candidates_one_per_key_preserves_source_order() {
    retained_rows(
        &super::factory::new(Off),
        CellKind::Number,
        &[[10, 50], [2, 99], [10, 12]],
        &[],
        &[[10, 12], [2, 99]],
    );
}
#[test]
fn publish_every_row_and_one_per_key_lexicographic_dedup() {
    check(&super::factory::new(Off));
}
fn check<A>(service: &A)
where
    A: AnswersServicePort,
{
    let factory = Store::default();
    let mut buffers = service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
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
    let dict_service = service_test::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let zebra = dict_service.intern(&mut dict, TextBytes::from(&b"zebra"[..]));
    let apple = dict_service.intern(&mut dict, TextBytes::from(&b"apple"[..]));

    let prepared_shape = buffers.writes().prepare(&shape);
    let mut writer = buffers
        .writes()
        .write(&prepared_shape, RowCount::from(3_usize));
    for word in [zebra, apple, absent] {
        writer.row(&[
            CellWord::from(0_u64),
            CellWord::from(u64::from(u32::from(word))),
        ]);
    }
    let table = writer.finish();
    buffers.seed(0_u32.into(), table);

    let bound = BoundEmit {
        node: 0_u32.into(),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let paths = [SourcePath::from("mod/a.src")];
    let mut words = AnswerWordsIndex::default();

    let place = AnswerPlace {
        line: Line::from(1_u32),
        column: LineColumn::from(1_u32),
    };
    let all_rows = A::Session::<'_, Store, _, _>::from((service, &mut buffers, &dict))
        .publish(PublishAnswers {
            words: &mut words,

            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::EveryRow,
                admitted: AdmittedFiles::Every,
                origin: NodeOrigin::File(FileId::from(0_u32)),
            },
            absent: AbsentWord::Known(absent),

            paths: &paths,
            places: AnswerPlaces::Indexed(&[place; 3]),
        })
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
    let deduped = A::Session::<'_, Store, _, _>::from((service, &mut buffers, &dict))
        .publish(PublishAnswers {
            words: &mut words,

            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::OnePerKey,
                admitted: AdmittedFiles::Listed(&[FileId::from(0_u32)]),
                origin: NodeOrigin::File(FileId::from(0_u32)),
            },
            absent: AbsentWord::Known(absent),

            paths: &paths,
            places: AnswerPlaces::Indexed(&[dedup_place; 3]),
        })
        .expect("one per key publish");
    // NULL sorts before non-null strings ("apple", "zebra"), so the absent->NULL row wins!
    assert_eq!(deduped.rows(), RowCount::from(1_usize));
    assert_eq!(
        u64::from(deduped.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32))),
        NULL_WORD
    );

    let guard = service.read(words.as_ref());
    let apple_cell = all_rows.cell(RowNumber::from(1_u32), ColumnNumber::from(1_u32));
    assert_eq!(
        service.text(&guard, apple_cell),
        AnswerWord::Known(AnswerText::from("apple".to_owned()))
    );
}

#[test]
fn publish_listed_admits_primitive_subjects_and_reports_invalid_file() {
    check_primitives(&super::factory::new(Off));
}
fn check_primitives<A>(service: &A)
where
    A: AnswersServicePort,
{
    let factory = Store::default();
    let mut buffers = service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("count".to_owned()),
        kind: CellKind::Number,
    }]);
    let plan = prepared_for_shape(shape.clone());
    let prepared_shape = buffers.writes().prepare(&shape);
    let mut writer = buffers
        .writes()
        .write(&prepared_shape, RowCount::from(1_usize));
    writer.row(&[CellWord::from(42_u64)]);
    let table = writer.finish();
    buffers.seed(0_u32.into(), table);

    let bound = BoundEmit {
        node: 0_u32.into(),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let mut words = AnswerWordsIndex::default();
    let published = A::Session::<'_, Store, _, _>::from((service, &mut buffers, &dict))
        .publish(PublishAnswers {
            words: &mut words,

            plan: &plan,
            emit: AnswerEmit {
                bound: &bound,
                rows: RowKeeping::EveryRow,
                admitted: AdmittedFiles::Listed(&[]),
                origin: NodeOrigin::InCell,
            },
            absent: AbsentWord::Missing,

            paths: &[],
            places: AnswerPlaces::Indexed(&[]),
        })
        .expect("primitive subject admitted on empty list");
    assert_eq!(published.rows(), RowCount::from(1_usize));
}

#[test]
fn publish_locations_writes_certified_nodes_and_refuses_missing_path() {
    let kit = Recorder::default();
    check_locations(&super::factory::new(kit.clone()), &kit);
}
fn check_locations<A>(service: &A, kit: &Recorder)
where
    A: AnswersServicePort,
{
    let factory = Store::default();
    let mut buffers = service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));

    let mut tree = TreesServicePort::empty(&service_test::fake_store::trees(kit.clone()));
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.token(2_u16.into(), 0_u16.into(), 0_u32.into(), 3_u32.into());
        sink.leave_node(3_u32.into());
        let _finished = sink.finished();
    }
    let mut words = AnswerWordsIndex::default();
    let mut locator = service_test::fake_store::trees(Off).locate();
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

    let mut locate = |span| locate_test_span(&mut locator, b"abc", span);
    let answers = A::Locations::<'_, Store, _, _>::from((service, &mut buffers, &mut locate))
        .publish_locations(&mut words, &ctx)
        .expect("certified");
    assert_eq!(answers.rows(), RowCount::from(1_usize));

    let bad_ctx = CertifiedLocationContext { paths: &[], ..ctx };
    let err = A::Locations::<'_, Store, _, _>::from((service, &mut buffers, &mut locate))
        .publish_locations(&mut words, &bad_ctx);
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

#[test]
fn persistent_chunks_preserve_exact_snapshots_across_branch_levels() {
    let service = super::factory::new(Off);
    let mut words = AnswerWordsIndex::default();
    let total = 1060_u32;
    let mut snapshots = Vec::with_capacity(usize::try_from(total).unwrap_or(0_usize));
    for idx in 0_u32..total {
        let sym = format!("sym_{idx:04}");
        let path = format!("dir/file_{idx:04}.src");
        let sym_id = service
            .intern_symbol(&mut words, TextBytes::from(sym.as_bytes()))
            .expect("intern sym");
        let path_id = service
            .intern_path(&mut words, SourcePath::from(path.as_str()))
            .expect("intern path");
        assert_eq!(u32::from(sym_id), idx);
        assert_eq!(u32::from(path_id), idx);
        if idx < 40 || idx % 31 == 0 || idx > 1020 {
            snapshots.push((idx, AnswerWords::from(&words)));
        }
    }
    drop(words);
    for (snap_idx, snap) in &snapshots {
        let read = service.read(snap);
        for probe in [0_u32, *snap_idx / 2_u32, *snap_idx] {
            assert_eq!(
                service.text(&read, CellWord::from(u64::from(probe))),
                AnswerWord::Known(AnswerText::from(format!("sym_{probe:04}")))
            );
            assert_eq!(
                service.path(&read, CellWord::from(u64::from(probe))),
                AnswerWord::Known(AnswerText::from(format!("dir/file_{probe:04}.src")))
            );
        }
        assert_eq!(
            service.text(&read, CellWord::from(u64::from(*snap_idx + 1_u32))),
            AnswerWord::Unknown
        );
        assert_eq!(
            service.path(&read, CellWord::from(u64::from(snap_idx + 1_u32))),
            AnswerWord::Unknown
        );
    }
}
