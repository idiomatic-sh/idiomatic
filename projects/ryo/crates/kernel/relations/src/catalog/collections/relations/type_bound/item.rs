//! The `type_bound` relation: a trait bound on a generic parameter or associated type, with its enclosing declaration.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::TypeBound;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = TypeBound;
}

/// The declaration of `type_bound`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! type_bound {
    (@marker) => {
        /// `type_bound`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct TypeBound;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item TypeBound,
            row {
                /// One row of `type_bound`.
                TypeBoundRow
            },
            column {
                /// The columns of `type_bound`.
                TypeBoundColumn
            },
            expected {
                /// One row of `type_bound` as a fixture states it.
                TypeBoundExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [Occurrence],
            columns {
                /// The bound occurrence: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// Enclosing `fn`, `impl`, `trait`, `struct`, `enum`, or `type-alias` declaration.
                owner Owner: NodeId => Node;
                /// Bounded generic parameter or associated type name as written.
                param Param: Symbol => Symbol;
                /// Trait bound path as written.
                bound Bound: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the bound is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
