//! The `assigns` relation: the string literal a single-name `let` binds, linked to the binding and the literal.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Assigns;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Assigns;
}

/// The declaration of `assigns`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! assigns {
    (@marker) => {
        /// `assigns`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Assigns;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Assigns,
            row {
                /// One row of `assigns`.
                AssignsRow
            },
            column {
                /// The columns of `assigns`.
                AssignsColumn
            },
            expected {
                /// One row of `assigns` as a fixture states it.
                AssignsExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [],
            columns {
                /// The assignment: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// The binding: its file and where it starts.
                binding Binding: NodeId => Node;
                /// The literal: its file and where it starts.
                value Value: NodeId => Node;
                /// The function that holds it, or the file's start.
                owner Owner: NodeId => Node;
                /// The file it is in.
                file File: FileId => File;
                /// Where the value is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
