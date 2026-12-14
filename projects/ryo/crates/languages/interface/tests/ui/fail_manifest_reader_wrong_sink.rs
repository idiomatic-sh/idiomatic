//! An item cannot be registered with a sink that does not accept its rows.
use ryo_language::{FileId, ManifestItem, ManifestReader, WorkspaceMember};

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(FileId) |input, _symbols|
    model file: FileId = (Some(*input.derived)) {
        row { workspace: value(*file), package: value(*file), }
    }
}

const READER: ManifestReader<WorkspaceMember, FileId, instrumentation::Off, ()> =
    Members::READER;

fn main() {
    let _ = READER;
}
