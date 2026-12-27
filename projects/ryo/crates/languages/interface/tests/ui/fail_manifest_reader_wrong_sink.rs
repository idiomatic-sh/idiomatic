//! An item cannot be registered with a sink that does not accept its rows.
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::cells::types::FileId;

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(FileId) |input, _symbols|
    model file: FileId = (ryo_language::project::concepts::project_entry::interface::ManifestModel::Present(*input.derived)) {
        row { workspace: value(*file), package: value(*file), }
    }
}

fn check<W: ManifestServicePort>() {
    let _: ManifestReader<WorkspaceMember, FileId, W, ()> = Members::READER;
}

fn main() {}
