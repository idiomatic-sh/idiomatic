//! Project membership answers from an explicitly declared search scope and observed candidates.
use crate::domain::links::types::Linked;
use crate::domain::project_namespace::{
    constants,
    types::{EntryKind, MembershipState, NamespaceMemberships},
};
use crate::types::{ManifestSymbols as _, PythonSemantics};

/// Reads the membership of imported roots, including explicit uncertainty.
pub(crate) struct ProjectNamespaceMembershipItem;
ryo_language::reads! {
    ProjectNamespaceMembershipItem => ryo_language::ProjectNamespaceMembership, manifests(Linked) |input, symbols|
    model memberships: NamespaceMemberships = (Some(input.derived.namespace_memberships.clone())) {
        each (&memberships.incomplete_notes) as file {
            partial_at *file, constants::UNKNOWN_NOTES => ryo_language::Missing::Any;
        }
        each (&memberships.rows) as membership {
            each ((membership.state == MembershipState::Unknown).then_some(membership.file)) as file {
                partial_at file, constants::UNKNOWN_CONTEXT => ryo_language::Missing::Any;
            }
            row {
                file: value(membership.file),
                root: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(membership.root.0.as_ref()))),
                path: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(membership.path.0.as_ref()))),
                membership: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(match membership.state {
                    MembershipState::Present => constants::PRESENT,
                    MembershipState::Absent => constants::ABSENT,
                    MembershipState::Unknown => constants::UNKNOWN,
                }))),
                kind: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(match membership.kind {
                    EntryKind::Module => super::constants::MODULE,
                    EntryKind::Package => super::constants::PACKAGE,
                    EntryKind::Namespace => super::constants::NAMESPACE,
                    EntryKind::Absent => super::constants::ABSENT,
                    EntryKind::Unknown => crate::domain::language::constants::UNKNOWN,
                }))),
            }
        }
    }
}
