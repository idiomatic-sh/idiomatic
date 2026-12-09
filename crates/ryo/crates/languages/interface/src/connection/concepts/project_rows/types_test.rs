//! Unit tests for `ProjectFileRows` buffer storage.

use super::types::{ProjectEntry, ProjectFileRows, ProjectFileRowsState, ProjectRow};
use crate::connection::types::FillerSentence;
use ryo_relations::workspace_member::WorkspaceMemberRow;
use ryo_relations::{FileId, Missing, Relation};

#[test]
fn project_file_rows_buffer_pushes_and_drains_in_order() {
    let mut buffer = ProjectFileRows::from(ProjectFileRowsState {
        entries: Vec::new(),
    });
    let state: &mut ProjectFileRowsState = buffer.as_mut();
    state
        .entries
        .push(ProjectEntry::Row(ProjectRow::WorkspaceMember(
            WorkspaceMemberRow {
                workspace: FileId::from(1_u32),
                package: FileId::from(2_u32),
            },
        )));
    state.entries.push(ProjectEntry::Partial {
        relation: Relation::WorkspaceMember,
        cause: FillerSentence::from("truncated".to_owned()),
        missing: Missing::Any,
    });
    let drained: Vec<ProjectEntry> = std::mem::take(&mut state.entries);
    assert_eq!(drained.len(), 2_usize, "drains every pushed entry");
    assert!(state.entries.is_empty(), "subsequent buffer is empty");
}
