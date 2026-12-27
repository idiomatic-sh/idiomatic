//! Reject a manifest item bound to a different relation or derived model.
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest_item::interface::ManifestRoute;
use ryo_relations::catalog::schema::{PackageDependency, WorkspaceMember};
use ryo_relations::cells::types::FileId;

struct Entry;
ryo_language::reads! {
 Entry => WorkspaceMember, manifests(Vec<FileId>) |input, _symbols|
 model members: &[FileId] = (ryo_language::project::concepts::project_entry::interface::ManifestModel::Present(input.derived.as_slice())) {
    each (members.iter().copied()) as file {
       row {workspace: value(file), package: value(file),}
    }
 }
}

fn relation<W: ManifestServicePort, T: ManifestRoute<PackageDependency, Vec<FileId>, W>>() {}
fn derived<W: ManifestServicePort, T: ManifestRoute<WorkspaceMember, (), W>>() {}

fn check<W: ManifestServicePort>() {
    relation::<W, Entry>();
    derived::<W, Entry>();
}

fn main() {}
