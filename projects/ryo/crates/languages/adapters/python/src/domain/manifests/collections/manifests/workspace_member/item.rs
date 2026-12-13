//! The `workspace_member` relation of the language: each package a `uv` workspace holds, by the patterns of its members less those of
//! its exclusions.

use crate::domain::links::types::Linked;

use crate::domain::packages::constants::MISSING_PROJECTION;

/// Answers the `workspace-member` rows of the repository's Python manifests and files.
pub(crate) struct WorkspaceMemberItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    WorkspaceMemberItem => ryo_language::WorkspaceMember, manifests(Linked) |input, symbols|
    model linked: Linked = (Some(input.derived)) {
        each (linked.holdings.is_none().then_some(MISSING_PROJECTION)) as reason {
            partial reason => ryo_language::Missing::Any;
        }
        each (linked.holdings.as_ref()) as wired {
            each (&wired.refused) as refused {
                partial refused.0 => ryo_language::Missing::Any;
            }
            each (&wired.rows) as holding {
                row { workspace: value(holding.workspace), package: value(holding.package) }
            }
        }
    }
}
