//! Observed project entry kinds for the dotted prefixes of an absolute import.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ProjectNamespaceMembership;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ProjectNamespaceMembership;
}

#[macro_export]
#[doc(hidden)]
macro_rules! project_namespace_membership {
    (@marker) => {
        /// Project-produced namespace membership, independent of import resolution.
        #[derive(Clone, Copy, Debug)]
        pub struct ProjectNamespaceMembership;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item ProjectNamespaceMembership,
            row { /// One observed dotted prefix of an imported project path.
                ProjectNamespaceMembershipRow },
            column { /// Namespace membership columns.
                ProjectNamespaceMembershipColumn },
            expected { /// One independently expected membership row.
                ProjectNamespaceMembershipExpectedRow },
            class Manifest,
            scope Project,
            notes Needed,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The file that imports the root.
                file File: FileId => File;
                /// The first component of an absolute import.
                root Root: Symbol => Symbol;
                /// The dotted import path prefix observed beneath the declared search roots.
                path Path: Symbol => Symbol;
                /// Present, absent, or unknown within the declared project scope.
                membership Membership: Symbol => Symbol;
                /// Module, package, namespace, absent, or unknown observed at that prefix.
                kind Kind: Symbol => Symbol;
            }
        }
    };
}
