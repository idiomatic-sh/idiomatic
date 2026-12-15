//! Compiled external consumers of typed rows, catalog metadata and file-scoped notifications.
#![cfg(test)]
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::{
    schema::{SyntaxChild, SyntaxChildRow},
    types::Relation,
};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::{FileId, Integer};
use ryo_relations::form::interface::FormServicePort as _;
use ryo_relations::form::schema::{EncodedEntry, TypedEntry};
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::row_writer::types::{Missing, PartialReport, ReportScope, ReportText, RowKind};
use ryo_relations::rows::interface::{RowWriter, RowsServicePort};
use ryo_table::table::types::CellWord;

/// Assemble the production graph for this external caller.
#[path = "support/composition/builder.rs"]
mod composition;

#[derive(Default)]
struct FileSink {
    total_rows: usize,
    partials: Vec<(FileId, String, Missing)>,
}

impl<Row> RowsServicePort<Row> for FileSink {
    fn write(&mut self, _: Row) {
        self.total_rows += 1;
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        <Self as RowsServicePort<Row>>::partial_at(self, FileId::from(0), report, missing);
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partials
            .push((file, <&str>::from(report).to_owned(), missing));
    }
}

fn submit(writer: &mut impl RowWriter, row: SyntaxChildRow, file: FileId, missing: Missing) {
    RowsServicePort::<SyntaxChildRow>::write(writer, row);
    RowsServicePort::<SyntaxChildRow>::partial_at(writer, file, ReportText::UNLOCATED, missing);
}

#[test]
fn a_project_writer_accepts_a_typed_row_and_file_scoped_partial() {
    let ordinal = Integer::from(7_i64.to_le_bytes());
    let file = FileId::from(19);
    let row = SyntaxChildRow {
        parent: 3_u64.into(),
        child: 5_u64.into(),
        ordinal,
        field: 11_u32.into(),
        file,
    };
    let mut sink = FileSink::default();
    submit(&mut sink, row, file, Missing::Kind("field".into()));
    assert_eq!(sink.total_rows, 1);
    assert_eq!(
        sink.partials,
        [(
            file,
            String::from("unlocated"),
            Missing::Kind(RowKind::from("field"))
        )]
    );
}

#[test]
fn catalog_metadata_and_row_encoding_agree_in_external_column_order() {
    let catalog = composition::catalog(Off);
    let relation = Relation::SyntaxChild;
    let columns = catalog.columns(relation);
    let names: Vec<_> = columns
        .iter()
        .map(|column| <&str>::from(catalog.column_name(*column)))
        .collect();
    assert_eq!(names, ["parent", "child", "ordinal", "field", "file"]);
    let words: [CellWord; 5] = catalog.cells().encode_row::<SyntaxChild>(SyntaxChildRow {
        parent: 31_u64.into(),
        child: 41_u64.into(),
        ordinal: (-3_i64).into(),
        field: 17_u32.into(),
        file: FileId::from(23),
    });
    let expected = [31, 41, (-3_i64).cast_unsigned(), 17, 23].map(CellWord::from);
    assert_eq!(words, expected);
}

#[derive(Clone)]
struct ProjectWriter;

impl RowWriterServicePort for ProjectWriter {
    fn deliver<'a>(
        &self,
        _: ReportScope,
        report: ReportText<'a>,
        missing: Missing,
    ) -> PartialReport<'a> {
        PartialReport::Project(report, missing)
    }
}

#[test]
fn an_external_caller_selects_the_writer_without_changing_the_catalog() {
    let normal = composition::catalog(Off);
    let selected = composition::with_writer(ProjectWriter, Off);
    let file = FileId::from(7);
    let scope = ReportScope::File(file);
    let text = ReportText::from("partial");
    let missing = Missing::Kind("function".into());
    assert_eq!(
        normal.row_writer().deliver(scope, text, missing),
        PartialReport::File(file, text, missing)
    );
    assert_eq!(
        selected.row_writer().deliver(scope, text, missing),
        PartialReport::Project(text, missing)
    );
    let batch = || {
        [TypedEntry::Partial {
            relation: Relation::SyntaxChild,
            scope,
            report: text,
            missing,
        }]
    };
    assert!(
        normal
            .form()
            .project_rows(batch())
            .eq([EncodedEntry::Partial(
                Relation::SyntaxChild,
                PartialReport::File(file, text, missing),
            )])
    );
    assert!(
        selected
            .form()
            .project_rows(batch())
            .eq([EncodedEntry::Partial(
                Relation::SyntaxChild,
                PartialReport::Project(text, missing),
            )])
    );
}
