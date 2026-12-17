//! An item cannot be registered with a sink that does not accept its rows.
use instrumentation::Off;
use ryo_language::connection::concepts::manifest::types::ManifestReader;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::cells::types::FileId;

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(FileId) |input, _symbols|
    model file: FileId = (Some(*input.derived)) {
        row { workspace: value(*file), package: value(*file), }
    }
}

const READER: ManifestReader<WorkspaceMember, FileId, Off, ()> = Members::READER;

fn main() {
    let _ = READER;
}
