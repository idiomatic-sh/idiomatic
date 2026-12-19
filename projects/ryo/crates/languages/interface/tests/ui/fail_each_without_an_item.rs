//! each_without_an_item: the compiler rejects this.

use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::cells::types::FileId;

struct MemberEntry {
    workspace: FileId,
    package: FileId,
}

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (Some(input.derived.as_slice())) {
        each (entries.iter()) {
            row {
                workspace: value(entry.workspace),
                package: value(entry.package),
            }
        }
    }
}

fn main() {}
