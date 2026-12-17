//! Reject a manifest item bound to a different relation or derived model.
use instrumentation::Off;
use ryo_language::project::concepts::linked::interface::ManifestRoute;
use ryo_language::project::concepts::linked::types::ManifestDispatcher;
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

fn relation<T: ManifestRoute<Entry, PackageDependency, Vec<FileId>, Off>>() {}
fn derived<T: ManifestRoute<Entry, WorkspaceMember, (), Off>>() {}

fn main() {
    relation::<ManifestDispatcher<Off>>();
    derived::<ManifestDispatcher<Off>>();
}
