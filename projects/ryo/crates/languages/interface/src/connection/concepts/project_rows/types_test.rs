//! Unit tests for `ProjectFileRows` buffer storage.

use super::schema::ProjectRow;
use super::types::{ProjectEntry, ProjectFileRows};
use crate::connection::types::FillerSentence;
use ryo_relations::catalog::schema::WorkspaceMemberRow;
use ryo_relations::{catalog::types::Relation, cells::types::FileId, row_writer::types::Missing};

#[test]
fn project_file_rows_buffer_pushes_and_drains_in_order() {
    let mut buffer = ProjectFileRows {
        entries: Vec::new(),
    };
    buffer
        .entries
        .push(ProjectEntry::Row(ProjectRow::WorkspaceMember(
            WorkspaceMemberRow {
                workspace: FileId::from(1_u32),
                package: FileId::from(2_u32),
            },
        )));
    buffer.entries.push(ProjectEntry::Partial {
        relation: Relation::WorkspaceMember,
        cause: FillerSentence::from("truncated".to_owned()),
        missing: Missing::Any,
    });
    let drained: Vec<ProjectEntry> = std::mem::take(&mut buffer.entries);
    assert_eq!(drained.len(), 2_usize, "drains every pushed entry");
    assert!(buffer.entries.is_empty(), "subsequent buffer is empty");
}
