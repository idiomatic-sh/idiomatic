//! Reject a manifest item bound to a different relation or derived model.
use instrumentation::Off;
use ryo_language::connection::concepts::manifest_item::interface::ManifestRoute;
use ryo_relations::catalog::schema::{PackageDependency, WorkspaceMember};
use ryo_relations::cells::types::FileId;

struct Entry;
ryo_language::reads! {
 Entry => WorkspaceMember, manifests(Vec<FileId>) |input, _symbols|
 model members: &[FileId] = (Some(input.derived.as_slice())) {
    each (members.iter().copied()) as file {
       row {workspace: value(file), package: value(file),}
    }
 }
}

fn relation<T: ManifestRoute<PackageDependency, Vec<FileId>, Off>>() {}
fn derived<T: ManifestRoute<WorkspaceMember, (), Off>>() {}

fn main() {
    relation::<Entry>();
    derived::<Entry>();
}
