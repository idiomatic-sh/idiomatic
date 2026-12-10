//! row_with_a_column_of_another_relation: the compiler rejects this.

use ryo_language::{FileId, WorkspaceMember};

struct MemberEntry {
    workspace: FileId,
    package: FileId,
}

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (Some(input.derived.as_slice())) {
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
