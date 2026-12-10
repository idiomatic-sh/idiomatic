//! row_with_an_unknown_form: the compiler rejects this.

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
                workspace: frobnicate(entry.workspace),
                package: value(entry.package),
            }
        }
    }
}

fn main() {}
