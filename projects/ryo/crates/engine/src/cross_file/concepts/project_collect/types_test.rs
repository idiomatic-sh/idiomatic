//! Unit tests for `ProjectRowCollector` staging rows and partials.

use super::types::{ProjectRowCollector, RawWord, RowWidth};
use ryo_relations::{
    catalog::types::FilesystemFileRow,
    catalog::types::Relation,
    cells::types::FileId,
    row_writer::interface::Rows as _,
    row_writer::types::{Missing, ReportText},
};

#[test]
fn project_row_collector_stages_rows_and_partials() {
    let mut collector = ProjectRowCollector::default();
    collector.write(FilesystemFileRow {
        path: FileId::from(3_u32),
    });
    <ProjectRowCollector as ryo_relations::row_writer::interface::Rows<FilesystemFileRow>>::partial(
        &mut collector,
        ReportText::from("incomplete"),
        Missing::Any,
    );
    <ProjectRowCollector as ryo_relations::row_writer::interface::Rows<FilesystemFileRow>>::partial_at(
        &mut collector,
        FileId::from(1_u32),
        ReportText::from("file partial"),
        Missing::Any,
    );

    assert_eq!(collector.rows.len(), 1_usize);
    assert_eq!(collector.rows[0].relation, Relation::FilesystemFile);
    assert_eq!(collector.rows[0].width, RowWidth(1_usize));
    assert_eq!(collector.words.as_slice(), &[RawWord(3_u64)]);
    assert_eq!(collector.partials.len(), 2_usize);
    assert_eq!(collector.partials[0].file, None);
    assert_eq!(collector.partials[1].file, Some(FileId::from(1_u32)));
}

#[test]
fn draining_typed_project_rows_preserves_words_and_partial_scope() {
    use ryo_language::ProjectFileRows;
    use ryo_relations::catalog::types::SourceDependencyRow;
    use ryo_relations::cells::service::RowEncoder;
    use ryo_relations::form::interface::ProjectRows as _;
    use ryo_relations::form::service::FormService;
    let kit = instrumentation::recording::Recorder::default();
    let projector = FormService::new(
        RowEncoder::new(kit.clone()),
        ryo_relations::row_writer::service::RowWriterService::new(kit.clone()),
        kit.clone(),
    );
    let mut staged = ProjectFileRows::new();
    staged.write(SourceDependencyRow {
        source: 3_u32.into(),
        target: 7_u32.into(),
        span: ryo_table::table::types::ByteSpan {
            start: 2_u32.into(),
            end: 11_u32.into(),
        },
        written: 97_u32.into(),
    });
    <ProjectFileRows as ryo_relations::row_writer::interface::Rows<SourceDependencyRow>>::partial_at(
        &mut staged,
        FileId::from(3),
        "short".into(),
        Missing::Any,
    );
    staged.write(FilesystemFileRow {
        path: FileId::from(11),
    });
    let mut collector = ProjectRowCollector::default();
    projector.project_rows(&mut staged, &mut collector);
    staged.drain_into(&mut collector);
    assert_eq!(collector.words, [3, 7, 8_589_934_603, 97, 11].map(RawWord));
    assert_eq!(collector.rows.len(), 2);
    assert_eq!(collector.rows[0].relation, Relation::SourceDependency);
    assert_eq!(collector.rows[0].width, RowWidth(4));
    assert_eq!(collector.rows[1].relation, Relation::FilesystemFile);
    assert_eq!(collector.rows[1].width, RowWidth(1));
    assert_eq!(collector.partials.len(), 1);
    assert_eq!(collector.partials[0].relation, Relation::SourceDependency);
    assert_eq!(collector.partials[0].file, Some(FileId::from(3)));
    assert_eq!(collector.partials[0].cause.as_ref(), "short");
    assert_eq!(collector.partials[0].missing, Missing::Any);
    let snapshot = kit.snapshot().expect("batch completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.cells.encode-row"].calls, 2);
    assert_eq!(points["relations.form.project"].calls, 1);
    assert_eq!(points["relations.row_writer.partial"].calls, 1);
}
