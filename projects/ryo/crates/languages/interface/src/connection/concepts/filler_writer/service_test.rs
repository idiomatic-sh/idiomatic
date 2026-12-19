//! Unit tests for `FillerWriter` and `run_fill` backed by the local pooled table mock.
use super::factory;
use super::interface::{BatchServicePort as _, FillerWriterServicePort};
use super::interface::{EmitServicePort, ProducerServicePort};
use super::types::FillResult;
use crate::connection::types::PartialOrigin;
use crate::connection::types::{FactAnswer, Fill, FillExtent, FillerSentence, PartialRows};
use crate::connection::types_test::test_tables;
use instrumentation::Off;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_relations::catalog::schema::{SyntaxError, SyntaxErrorRow};
use ryo_relations::cells;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText, RowKind};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol};
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Offset, RowNumber, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::types::ChildOrdinal;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const POINT_FILL_TAKE: PointName = instrumentation::point_literal(b"store.fill.take");
const POINT_FILL_COLUMN: PointName = instrumentation::point_literal(b"store.fill.column");

#[derive(Clone, Default)]
struct FillProbe {
    submissions: Arc<AtomicUsize>,
    rows: Arc<AtomicUsize>,
    takes: Arc<AtomicUsize>,
    columns: Arc<AtomicUsize>,
}

impl FillProbe {
    fn takes(&self) -> usize {
        self.takes.load(Ordering::SeqCst)
    }

    fn columns(&self) -> usize {
        self.columns.load(Ordering::SeqCst)
    }
}

impl Instruments for FillProbe {
    type Start = (PointName, usize);

    fn enter(&self, point: PointName) -> Self::Start {
        if point == POINT_FILL_TAKE {
            let _prev = self.takes.fetch_add(1_usize, Ordering::SeqCst);
        }
        if point == POINT_FILL_COLUMN {
            let _prev = self.columns.fetch_add(1_usize, Ordering::SeqCst);
        }
        (point, self.columns())
    }

    fn leave(&self, (point, before): Self::Start, counts: &[MeasurementCount]) {
        if point == instrumentation::point_literal(b"language.columns.submit") {
            assert_eq!(
                self.columns() - before,
                7,
                "one submission contains exactly the seven columns"
            );
            let [count] = counts else {
                panic!("expected one count")
            };
            assert_eq!(count.name, instrumentation::count_literal(b"rows"));
            let _previous = self.rows.fetch_add(
                usize::try_from(u64::from(count.value)).expect("fixture row count fits"),
                Ordering::SeqCst,
            );
            let _previous_submissions = self.submissions.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

fn syntax_error_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "message".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "phase".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "impact".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "code".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: "span".to_owned().into(),
            kind: CellKind::Span,
        },
    ])
}

fn sample_row(file: u32, ordinal: u32, message: u32) -> SyntaxErrorRow {
    SyntaxErrorRow {
        id: cells::factory::new(Off).diagnostic_id(FileId::from(file), ChildOrdinal::from(ordinal)),
        message: Symbol::from(message),
        phase: Symbol::from(10_u32),
        impact: Symbol::from(11_u32),
        code: Symbol::from(12_u32),
        file: FileId::from(file),
        span: ByteSpan {
            start: Offset::from(ordinal),
            end: Offset::from(ordinal + 1_u32),
        },
    }
}

enum FillCase {
    TwoRowsPartialFirst,
    PartialAtFirst,
    Absent,
    LateRefusal,
    RepeatedPartials,
}

impl ProducerServicePort<SyntaxError> for FillCase {
    type Session<'a, T>
        = (Self, &'a mut T)
    where
        T: Rows<SyntaxErrorRow> + 'a;
}
impl<T: Rows<SyntaxErrorRow>> EmitServicePort for (FillCase, &mut T) {
    fn emit(self) -> Fill {
        let (case, rows) = self;
        match case {
            FillCase::TwoRowsPartialFirst => {
                rows.write(sample_row(1_u32, 0_u32, 100_u32));
                rows.partial(ReportText::from("first cause"), Missing::Any);
                rows.partial_at(
                    FileId::from(2_u32),
                    ReportText::from("second cause"),
                    Missing::Kind(RowKind::from("syntax")),
                );
                rows.write(sample_row(1_u32, 1_u32, 200_u32));
                Fill::Written(FillExtent::Asked)
            }
            FillCase::PartialAtFirst => {
                rows.partial_at(
                    FileId::from(5_u32),
                    ReportText::from("at-first"),
                    Missing::Kind(RowKind::from("block")),
                );
                rows.partial(ReportText::from("later"), Missing::Any);
                Fill::Written(FillExtent::Asked)
            }
            FillCase::LateRefusal => {
                rows.write(sample_row(1, 0, 100));
                Fill::Absent(AbsenceCause::NotYetRead)
            }
            FillCase::Absent => Fill::Absent(AbsenceCause::NotYetRead),
            FillCase::RepeatedPartials => {
                rows.partial(ReportText::from("initial partial"), Missing::Any);
                for index in 0_u32..32_u32 {
                    rows.partial(
                        ReportText::from("repeated partial"),
                        Missing::Kind(RowKind::from("ignored")),
                    );
                    rows.partial_at(
                        FileId::from(index),
                        ReportText::from("repeated partial_at"),
                        Missing::Kind(RowKind::from("ignored-at")),
                    );
                }
                Fill::Written(FillExtent::Asked)
            }
        }
    }
}

#[test]
fn filler_writer_preserves_columns_and_partials() {
    let probe = FillProbe::default();
    let mut store = test_tables::open_worker(probe.clone());
    let prepared = store.prepare(&syntax_error_shape());
    let mut sink = store.write_filled(&prepared);

    let finished = check(
        &factory::new(cells::factory::new(Off), probe.clone()),
        &mut sink,
        FillCase::TwoRowsPartialFirst,
    );

    assert_eq!(probe.submissions.load(Ordering::SeqCst), 1);
    assert_eq!(probe.rows.load(Ordering::SeqCst), 2);
    assert_eq!(u64::from(finished.rows), 2_u64, "reports two written rows");
    assert_eq!(probe.takes(), 7_usize, "takes once per catalog column");
    assert_eq!(probe.columns(), 7_usize, "submits once per catalog column");
    let validated = match sink.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("filled table should validate: {error:?}"),
    };
    let table = store.bound(&validated);
    let packed = store.packed(&table);
    assert_eq!(
        packed.cell(RowNumber::from(1_u32), ColumnNumber::from(1_u32)),
        CellWord::from(200_u64)
    );
    let reader = store.read(&table);
    assert_eq!(
        usize::from(reader.rows()),
        2_usize,
        "two rows persisted in store"
    );
    assert_eq!(
        reader.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32)),
        CellWord::from(100_u64),
        "first row message cell matches"
    );
    assert_eq!(
        reader.cell(RowNumber::from(1_u32), ColumnNumber::from(1_u32)),
        CellWord::from(200_u64),
        "second row message cell matches"
    );
    assert_eq!(
        finished.answer,
        FactAnswer::Partial(PartialRows {
            origin: PartialOrigin::Unspecified,
            cause: FillerSentence::from("first cause".to_owned()),
            missing: Missing::Any,
        }),
        "retains first partial cause and missing scope"
    );

    let mut reverse_sink = store.write_filled(&prepared);
    let reverse = check(
        &factory::new(cells::factory::new(Off), probe.clone()),
        &mut reverse_sink,
        FillCase::PartialAtFirst,
    );
    assert_eq!(
        probe.submissions.load(Ordering::SeqCst),
        2,
        "an empty written fill still submits all columns"
    );
    assert_eq!(probe.rows.load(Ordering::SeqCst), 2);
    assert_eq!(
        reverse.answer,
        FactAnswer::Partial(PartialRows {
            origin: PartialOrigin::File(FileId::from(5_u32)),
            cause: FillerSentence::from("at-first".to_owned()),
            missing: Missing::Kind(RowKind::from("block")),
        }),
        "partial_at first retains exact first cause and missing kind"
    );
}

#[test]
fn absent_fill_leaves_table_fill_untouched() {
    let probe = FillProbe::default();
    let mut store = test_tables::open_worker(probe.clone());
    let prepared = store.prepare(&syntax_error_shape());
    let mut sink = store.write_filled(&prepared);

    let result = check(
        &factory::new(cells::factory::new(Off), probe.clone()),
        &mut sink,
        FillCase::Absent,
    );
    assert_eq!(
        result.answer,
        FactAnswer::Refused(AbsenceCause::NotYetRead),
        "absent returns Refused with the exact cause"
    );
    assert_eq!(probe.takes(), 0_usize, "absent fill takes zero spares");
    assert_eq!(
        probe.submissions.load(Ordering::SeqCst),
        0,
        "refusal submits no columns"
    );
    assert_eq!(probe.columns(), 0_usize, "absent fill submits zero columns");
}

#[test]
fn repeated_partial_reports_keep_first_and_skip_redundant_entries() {
    let probe = FillProbe::default();
    let mut store = test_tables::open_worker(probe.clone());
    let prepared = store.prepare(&syntax_error_shape());
    let mut sink = store.write_filled(&prepared);

    let result = check(
        &factory::new(cells::factory::new(Off), probe.clone()),
        &mut sink,
        FillCase::RepeatedPartials,
    );

    assert_eq!(
        result.answer,
        FactAnswer::Partial(PartialRows {
            origin: PartialOrigin::Unspecified,
            cause: FillerSentence::from("initial partial".to_owned()),
            missing: Missing::Any,
        }),
        "repeated partial and partial_at calls preserve only the first report"
    );
}

#[test]
fn refused_rows_are_never_published() {
    let probe = FillProbe::default();
    let mut store = test_tables::open_worker(probe.clone());
    let prepared = store.prepare(&syntax_error_shape());
    let mut sink = store.write_filled(&prepared);
    let result = check(
        &factory::new(cells::factory::new(Off), probe.clone()),
        &mut sink,
        FillCase::LateRefusal,
    );
    assert_eq!(result.answer, FactAnswer::Refused(AbsenceCause::NotYetRead));
    assert_eq!(u64::from(result.rows), 0);
    assert_eq!(probe.takes(), 7);
    assert_eq!(probe.columns(), 0);
    assert_eq!(probe.submissions.load(Ordering::SeqCst), 0);
}

fn check<W, T>(writer: &W, sink: &mut T, case: FillCase) -> FillResult
where
    W: FillerWriterServicePort,
    T: TableFillServicePort,
{
    W::Batch::<'_, SyntaxError, T, FillCase>::from((writer, sink, case)).run::<7>()
}
