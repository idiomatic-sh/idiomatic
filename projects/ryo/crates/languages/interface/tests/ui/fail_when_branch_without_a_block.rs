//! when_branch_without_a_block: the compiler rejects this.

use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::cells::types::FileId;

struct MemberEntry {
    workspace: FileId,
    package: FileId,
    include: bool,
}

fn include(entry: &MemberEntry) -> bool {
    entry.include
}

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (ryo_language::project::concepts::project_entry::interface::ManifestModel::Present(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            when include(entry) {
                true => row {
                    workspace: value(entry.workspace),
                    package: value(entry.package),
                }
                false => {}
            }
        }
    }
}

fn main() {}
