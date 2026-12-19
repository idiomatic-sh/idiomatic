//! Concrete replacement and lexical-shadow associations between distinct declaration occurrences.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::BindingShadow;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = BindingShadow;
}

/// Declare the reusable static binding fact.
#[macro_export]
#[doc(hidden)]
macro_rules! binding_shadow {
    (@marker) => {
        /// Concrete replacement and lexical-shadow associations between distinct declaration occurrences.
        #[derive(Clone, Copy, Debug)]
        pub struct BindingShadow;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
        item BindingShadow,
        row { /// One explicit binding-analysis observation.
        BindingShadowRow },
        column { /// Public fact columns.
        BindingShadowColumn },
        expected { /// Independently specified observation.
        BindingShadowExpectedRow },
        class Code,
        scope File,
        notes Unneeded,
        form Filled(Many(Binding)),
        size PerElement,
        keys [Binding],
        columns {
        /// Current actual defines.id.
        binding Binding: NodeId => Node;
        /// Previous actual defines.id; no fake absent declaration.
        previous Previous: NodeId => Node;
        /// Namespace owning the current declaration.
        scope Scope: NodeId => Node;
        /// Namespace owning the previous declaration.
        previous_scope PreviousScope: NodeId => Node;
        /// Execution boundary in which this association is established.
        phase Phase: NodeId => Node;
        /// Same-namespace replacement or lexical-ancestor shadowing.
        relationship Relationship: Symbol => Symbol;
        /// Source file defining these identities.
        file File: FileId => File;
        }
        }
    };
}
