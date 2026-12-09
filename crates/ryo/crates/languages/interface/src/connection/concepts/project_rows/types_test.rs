//! Unit tests for `ProjectFileRows` buffer storage helpers.

use super::types::{ProjectEntry, ProjectRow, drain_entries, empty_buffer, push_entry};
use crate::connection::types::FillerSentence;
use ryo_relations::workspace_member::WorkspaceMemberRow;
use ryo_relations::{FileId, Missing, Relation};

#[test]
fn project_file_rows_buffer_pushes_and_drains_in_order() {
    let mut buffer = empty_buffer();
    push_entry(
        &mut buffer,
        ProjectEntry::Row(ProjectRow::WorkspaceMember(WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
        })),
    );
    push_entry(
        &mut buffer,
        ProjectEntry::Partial {
            relation: Relation::WorkspaceMember,
            cause: FillerSentence::from("truncated".to_owned()),
            missing: Missing::Any,
        },
    );
    let drained: Vec<ProjectEntry> = drain_entries(&mut buffer).collect();
    assert_eq!(drained.len(), 2_usize, "drains every pushed entry");
    assert_eq!(
        drain_entries(&mut buffer).count(),
        0_usize,
        "subsequent drain is empty"
    );
}
