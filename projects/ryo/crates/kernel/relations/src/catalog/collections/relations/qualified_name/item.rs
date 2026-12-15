//! Proven lexical origins of expressions, independent of lint policy.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::QualifiedName;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = QualifiedName;
}

/// Declare canonical provenance and numeric language-version components.
#[macro_export]
#[doc(hidden)]
macro_rules! qualified_name {
    (@marker) => {
        /// The canonical imported or builtin name of an expression.
        #[derive(Clone, Copy, Debug)]
        pub struct QualifiedName;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item QualifiedName,
            row { /// One expression's lexical origin.
                QualifiedNameRow },
            column { /// Columns describing lexical provenance.
                QualifiedNameColumn },
            expected { /// Independently stated lexical provenance.
                QualifiedNameExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The load expression, including nested attribute prefixes.
                id Id: NodeId => Node;
                /// Canonical imported/builtin name; unknown for dynamic or ambiguous identities.
                path Path: Symbol => Symbol;
                /// Origin category: import, builtin, local, unresolved, or ambiguous.
                provenance Provenance: Symbol => Symbol;
                /// First major language version supplying the builtin root binding. Zero for non-builtin provenance.
                since_major SinceMajor: Integer => Number;
                /// First minor language version supplying the builtin root binding. Zero for non-builtin provenance.
                since_minor SinceMinor: Integer => Number;
                /// The expression's file.
                file File: FileId => File;
                /// The expression's source interval.
                span Span: ByteSpan => Span;
            }
        }
    };
}
