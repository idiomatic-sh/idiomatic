//! Unit tests for `ProjectRowCollector` staging rows and partials.
use super::types::StagedProjectRows;
use super::types::{ProjectRowCollector, RawWord, RowWidth};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::{FilesystemFileRow, SourceDependencyRow};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_table::table::types::ByteSpan;

#[test]
fn project_row_collector_stages_rows_and_partials() {
    let projector = crate::scan::service_test::catalog(Off).form();
    let mut collector = StagedProjectRows(&projector, ProjectRowCollector::default());
    collector.write(FilesystemFileRow {
        path: FileId::from(3_u32),
    });
    <StagedProjectRows<_> as Rows<FilesystemFileRow>>::partial(
        &mut collector,
        ReportText::from("incomplete"),
        Missing::Any,
    );
    <StagedProjectRows<_> as Rows<FilesystemFileRow>>::partial_at(
        &mut collector,
        FileId::from(1_u32),
        ReportText::from("file partial"),
        Missing::Any,
    );

    let collector = collector.1;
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
    let kit = Recorder::default();
    let projector = crate::scan::service_test::catalog(kit.clone());
    let mut staged = ProjectFileRows::default();
    staged.write(SourceDependencyRow {
        source: 3_u32.into(),
        target: 7_u32.into(),
        span: ByteSpan {
            start: 2_u32.into(),
            end: 11_u32.into(),
        },
        written: 97_u32.into(),
    });
    <ProjectFileRows as Rows<SourceDependencyRow>>::partial_at(
        &mut staged,
        FileId::from(3),
        "short".into(),
        Missing::Any,
    );
    staged.write(FilesystemFileRow {
        path: FileId::from(11),
    });
    let form = projector.form();
    let mut output = StagedProjectRows(&form, ProjectRowCollector::default());
    let _delivery = Delivery::from((&mut staged, &mut output));
    let collector = output.1;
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
    // Delivery streams one entry per projection, including the partial report.
    assert_eq!(points["relations.form.project"].calls, 3);
    assert_eq!(points["relations.row_writer.partial"].calls, 1);
}
