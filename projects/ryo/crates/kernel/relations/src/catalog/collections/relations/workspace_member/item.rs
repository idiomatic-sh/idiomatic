//! The `workspace_member` relation: one row for each package a workspace holds.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::WorkspaceMember;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = WorkspaceMember;
}

/// The declaration of `workspace_member`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! workspace_member {
    (@marker) => {
        /// `workspace_member`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct WorkspaceMember;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item WorkspaceMember,
            row {
                /// One row of `workspace_member`.
                WorkspaceMemberRow
            },
            column {
                /// The columns of `workspace_member`.
                WorkspaceMemberColumn
            },
            expected {
                /// One row of `workspace_member` as a fixture states it.
                WorkspaceMemberExpectedRow
            },
            class Manifest,
            scope Project,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The workspace: its manifest.
                workspace Workspace: FileId => File;
                /// The member package: its manifest.
                package Package: FileId => File;
            }
        }
    };
}
