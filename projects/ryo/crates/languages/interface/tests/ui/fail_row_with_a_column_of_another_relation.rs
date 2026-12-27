//! row_with_a_column_of_another_relation: the compiler rejects this.

use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::cells::types::FileId;

struct MemberEntry {
    workspace: FileId,
    package: FileId,
}

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (ryo_language::project::concepts::project_entry::interface::ManifestModel::Present(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            row {
                workspace: value(entry.workspace),
                package: value(entry.package),
                name: value(entry.package),
            }
        }
    }
}

fn main() {}
