//! Compiled external consumers of typed rows, catalog metadata and file-scoped notifications.
#![cfg(test)]

use ryo_relations::{
    Catalog as _, CatalogService, FileId, Missing, Relation, ReportText, RowKind, RowWriter, Rows,
    syntax_child::{SyntaxChild, SyntaxChildRow},
};
use ryo_table::CellWord;

#[derive(Default)]
struct FileSink {
    total_rows: usize,
    partials: Vec<(FileId, String, Missing)>,
}

impl<Row> Rows<Row> for FileSink {
    fn write(&mut self, _: Row) {
        self.total_rows += 1;
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        <Self as Rows<Row>>::partial_at(self, FileId::from(0), report, missing);
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partials
            .push((file, <&str>::from(report).to_owned(), missing));
    }
}

fn submit(writer: &mut dyn RowWriter, row: SyntaxChildRow, file: FileId, missing: Missing) {
    Rows::<SyntaxChildRow>::write(writer, row);
    Rows::<SyntaxChildRow>::partial_at(writer, file, ryo_relations::UNLOCATED, missing);
}

#[test]
fn a_project_writer_accepts_a_typed_row_and_file_scoped_partial() {
    const FIELD_KIND: RowKind = ryo_relations::row_writer::service::row_kind_literal(b"field");
    const ORDINAL: ryo_relations::Integer =
        ryo_relations::cells::service::integer_from_le_bytes(7_i64.to_le_bytes());
    let file = FileId::from(19);
    let row = SyntaxChildRow {
        parent: 3_u64.into(),
        child: 5_u64.into(),
        ordinal: ORDINAL,
        field: 11_u32.into(),
        file,
    };
    let mut sink = FileSink::default();
    submit(&mut sink, row, file, Missing::Kind(FIELD_KIND));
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
    use ryo_relations::RelationsItem as _;
    let catalog = CatalogService;
    let relation = Relation::SyntaxChild;
    let columns = catalog.columns(relation);
    let names: Vec<_> = columns
        .iter()
        .map(|column| <&str>::from(catalog.column_name(*column)))
        .collect();
    assert_eq!(names, ["parent", "child", "ordinal", "field", "file"]);
    let words = SyntaxChild::words(SyntaxChildRow {
        parent: 31_u64.into(),
        child: 41_u64.into(),
        ordinal: (-3_i64).into(),
        field: 17_u32.into(),
        file: FileId::from(23),
    });
    let expected = [31, 41, (-3_i64).cast_unsigned(), 17, 23].map(CellWord::from);
    assert_eq!(words, expected);
}
