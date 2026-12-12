//! Reject a manifest item bound to a different relation or derived model.
use ryo_language::{FileId, ManifestRoute, PackageDependency, WorkspaceMember};
struct Entry;
ryo_language::reads! {
 Entry => WorkspaceMember, manifests(Vec<FileId>) |input, _symbols|
 model members: &[FileId] = (Some(input.derived.as_slice())) {
    each (members.iter().copied()) as file {
       row {workspace: value(file), package: value(file),}
    }
 }
}

fn relation<T: ManifestRoute<PackageDependency, Vec<FileId>>>() {}
fn derived<T: ManifestRoute<WorkspaceMember, ()>>() {}

fn main() {
    relation::<Entry>();
    derived::<Entry>();
}
