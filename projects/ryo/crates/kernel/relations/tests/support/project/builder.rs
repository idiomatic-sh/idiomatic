//! A fixed-width dependency and a file-scoped partial from the typed project fixture.
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{Relation, SourceDependency, SourceDependencyRow};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::form::interface::{EncodedRows, FormServicePort as _, TypedBatch};
use ryo_relations::row_writer::interface::{RowWriter, RowWriterServicePort as _, Rows};
use ryo_relations::row_writer::types::{Missing, ReportScope, ReportText};
use ryo_table::table::types::{ByteSpan, CellWord};
use std::hint;

/// The exact source, target, span and spelling from the project fixture.
fn dependency() -> SourceDependencyRow {
    hint::black_box(SourceDependencyRow {
        source: 12_u32.into(),
        target: 91_u32.into(),
        span: ByteSpan {
            start: 100_u32.into(),
            end: 121_u32.into(),
        },
        written: 999_u32.into(),
    })
}

/// The external wire format stores the start offset in the high half.
pub(crate) fn encode_dependency(kit: impl Instruments) {
    let words = ryo_relations::factory::new(kit)
        .cells()
        .encode_row::<SourceDependency>(dependency());
    assert_eq!(
        hint::black_box(words).map(u64::from),
        [12, 91, 429_496_729_721, 999],
        "dependency fields must retain wire order and span halves"
    );
}

/// Drain the dependency and its partial at most once.
struct Batch(Option<SourceDependencyRow>);

impl TypedBatch for Batch {
    fn drain(&mut self, out: &mut impl RowWriter) {
        if let Some(row) = self.0.take() {
            out.write(row);
            Rows::<SourceDependencyRow>::partial_at(
                out,
                12_u32.into(),
                "truncated".into(),
                Missing::Any,
            );
        }
    }
}

/// Most recent event received by the fixed-size sink.
#[derive(Debug, PartialEq)]
enum Progress {
    /// Nothing delivered yet.
    Empty,
    /// Encoded words arrived.
    Row,
    /// File-scoped report arrived.
    Report,
    /// A direct partial operation dispatched the wrong kind of event.
    Unexpected,
}

impl EncodedRows for Progress {
    fn words(&mut self, relation: Relation, words: &[CellWord]) {
        assert_eq!(*self, Self::Empty, "row must be first");
        assert_eq!(
            relation,
            Relation::SourceDependency,
            "row belongs to the dependency relation"
        );
        assert!(
            words
                .iter()
                .copied()
                .map(u64::from)
                .eq([12, 91, 429_496_729_721, 999]),
            "projection must retain all encoded fields"
        );
        *self = Self::Row;
    }
    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        assert_eq!(*self, Self::Row, "partial follows the row");
        assert_eq!(
            relation,
            Relation::SourceDependency,
            "partial belongs to the dependency relation"
        );
        assert_eq!(
            scope,
            ReportScope::File(12_u32.into()),
            "partial belongs to the source file"
        );
        assert_eq!(
            <&str>::from(report),
            "truncated",
            "original report text must survive"
        );
        assert_eq!(missing, Missing::Any, "missing rows must be preserved");
        *self = Self::Report;
    }
}

/// A second drain must be empty and must never repeat the partial.
pub(crate) fn project_dependency(kit: impl Instruments) {
    let worker = ryo_relations::factory::new(kit);
    let mut batch = Batch(Some(dependency()));
    let mut sink = Progress::Empty;
    let form = worker.form();
    form.project_rows(&mut batch, &mut sink);
    assert_eq!(
        hint::black_box(&sink),
        &Progress::Report,
        "the first drain must emit the report"
    );
    form.project_rows(&mut batch, &mut sink);
    assert_eq!(
        hint::black_box(sink),
        Progress::Report,
        "the second drain must leave the report untouched"
    );
}

/// Direct delivery accepts only the expected file-scoped partial.
struct Reports(Progress);

impl Rows<SourceDependencyRow> for Reports {
    fn write(&mut self, _: SourceDependencyRow) {
        self.0 = Progress::Unexpected;
    }
    fn partial(&mut self, _: ReportText<'_>, _: Missing) {
        self.0 = Progress::Unexpected;
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        assert_eq!(self.0, Progress::Empty, "deliver the partial once");
        assert_eq!(u32::from(file), 12, "preserve the selected file");
        assert_eq!(
            <&str>::from(report),
            "truncated",
            "preserve the report text"
        );
        assert_eq!(missing, Missing::Any, "preserve missing rows");
        self.0 = Progress::Report;
    }
}

/// Report delivery must preserve file scope and avoid emitting a row.
pub(crate) fn deliver_partial(kit: impl Instruments) {
    let mut sink = Reports(Progress::Empty);
    ryo_relations::factory::new(kit).row_writer().deliver(
        &mut sink,
        hint::black_box(ReportScope::File(12_u32.into())),
        "truncated".into(),
        Missing::Any,
    );
    assert_eq!(
        hint::black_box(sink.0),
        Progress::Report,
        "the destination must receive the report"
    );
}
