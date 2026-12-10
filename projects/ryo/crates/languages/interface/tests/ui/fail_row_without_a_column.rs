//! row_without_a_column: the compiler rejects this.

use ryo_language::{FileId, WorkspaceMember};

struct MemberEntry {
    workspace: FileId,
}

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (Some(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            row {
                workspace: value(entry.workspace),
            }
        }
    }
}

fn main() {}
