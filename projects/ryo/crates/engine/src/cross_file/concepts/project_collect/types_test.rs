//! Unit tests for `ProjectRowCollector` staging rows and partials.

use super::types::{ProjectRowCollector, RawWord, RowWidth};
use ryo_relations::{
    FileId, Missing, Relation, ReportText, Rows as _, filesystem_file::FilesystemFileRow,
};

#[test]
fn project_row_collector_stages_rows_and_partials() {
    let mut collector = ProjectRowCollector::default();
    collector.write(FilesystemFileRow {
        path: FileId::from(3_u32),
    });
    <ProjectRowCollector as ryo_relations::Rows<FilesystemFileRow>>::partial(
        &mut collector,
        ReportText::from("incomplete"),
        Missing::Any,
    );
    <ProjectRowCollector as ryo_relations::Rows<FilesystemFileRow>>::partial_at(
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
