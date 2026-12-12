//! Reject a manifest item bound to a different relation or derived model.
use ryo_language::{FileId, ManifestDispatcher, ManifestRoute, PackageDependency, WorkspaceMember};
struct Entry;
ryo_language::reads! {
 Entry => WorkspaceMember, manifests(Vec<FileId>) |input, _symbols|
 model members: &[FileId] = (Some(input.derived.as_slice())) {
    each (members.iter().copied()) as file {
       row {workspace: value(file), package: value(file),}
    }
 }
}

fn relation<T: ManifestRoute<Entry, PackageDependency, Vec<FileId>, instrumentation::Off>>() {}
fn derived<T: ManifestRoute<Entry, WorkspaceMember, (), instrumentation::Off>>() {}

fn main() {
    relation::<ManifestDispatcher<instrumentation::Off>>();
    derived::<ManifestDispatcher<instrumentation::Off>>();
}
