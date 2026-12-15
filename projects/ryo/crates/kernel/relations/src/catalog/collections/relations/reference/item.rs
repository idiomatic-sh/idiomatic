//! The `reference` relation: a name used where it is not declared.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Reference;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Reference;
}

/// The declaration of `reference`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! reference {
    (@marker) => {
        /// `reference`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Reference;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Reference,
            row {
                /// One row of `reference`.
                ReferenceRow
            },
            column {
                /// The columns of `reference`.
                ReferenceColumn
            },
            expected {
                /// One row of `reference` as a fixture states it.
                ReferenceExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Unique(Occurrence)),
            size PerElement,
            keys [Occurrence],
            columns {
                /// The use: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// What encloses it: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The name used.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the use is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
