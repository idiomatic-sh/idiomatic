//! A nonempty workspace membership batch for allocation measurements.
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::catalog::schema::WorkspaceMemberRow;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as _;

/// Build a deterministic project delivery batch.
pub(crate) fn batch() -> ProjectFileRows {
    let mut batch = ProjectFileRows::default();
    batch.write(WorkspaceMemberRow {
        workspace: FileId::from(1),
        package: FileId::from(2),
    });
    batch
}
