//! A fixed-width dependency and a file-scoped partial from the typed project fixture.
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::{
    schema::{SourceDependency, SourceDependencyRow},
    types::Relation,
};
use ryo_relations::cells::interface::CellsServicePort as _;

use ryo_relations::form::interface::FormServicePort as _;
use ryo_relations::form::schema::{EncodedEntry, TypedEntry};
use ryo_relations::row_writer::interface::RowWriterServicePort as _;
use ryo_relations::row_writer::types::{Missing, PartialReport, ReportScope};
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
    let words = crate::composition::catalog(kit)
        .cells()
        .encode_row::<SourceDependency>(dependency());
    assert_eq!(
        hint::black_box(words).map(u64::from),
        [12, 91, 429_496_729_721, 999],
        "dependency fields must retain wire order and span halves"
    );
}

/// The fixture emits one row and one partial, then supplies an exhausted iterator.
pub(crate) fn project_dependency(kit: impl Instruments) {
    let worker = crate::composition::catalog(kit).form();
    let mut input = [
        TypedEntry::SourceDependency(dependency()),
        TypedEntry::Partial {
            relation: Relation::SourceDependency,
            scope: ReportScope::File(12_u32.into()),
            report: "truncated".into(),
            missing: Missing::Any,
        },
    ]
    .into_iter();
    let mut output = worker.project_rows(&mut input);
    assert_eq!(
        hint::black_box(output.next()),
        Some(EncodedEntry::SourceDependency(
            [12_u64, 91, 429_496_729_721, 999].map(CellWord::from)
        )),
        "projected fields must retain wire order, width and span halves"
    );
    assert_eq!(
        hint::black_box(output.next()),
        Some(EncodedEntry::Partial(
            Relation::SourceDependency,
            PartialReport::File(12_u32.into(), "truncated".into(), Missing::Any)
        )),
        "the original partial must follow its row"
    );
    assert_eq!(output.next(), None, "exactly two events must be delivered");
    drop(output);
    assert_eq!(
        worker.project_rows(&mut input).next(),
        None,
        "the drained source must remain empty"
    );
}

/// Report delivery must preserve file scope, original text and missing rows.
pub(crate) fn deliver_partial(kit: impl Instruments) {
    let partial = crate::composition::catalog(kit).row_writer().deliver(
        hint::black_box(ReportScope::File(12_u32.into())),
        "truncated".into(),
        Missing::Any,
    );
    assert_eq!(
        hint::black_box(partial),
        PartialReport::File(12_u32.into(), "truncated".into(), Missing::Any),
        "preserve the selected file, diagnostic and affected rows"
    );
}
