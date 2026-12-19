//! The `visibility` relation: the visibility a declaration is written with (`pub`, `pub(crate)`, `export`, `private`), as
//! written, on the declaration that carries it.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Visibility;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Visibility;
}

/// The declaration of `visibility`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! visibility {
    (@marker) => {
        /// `visibility`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Visibility;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Visibility,
            row {
                /// One row of `visibility`.
                VisibilityRow
            },
            column {
                /// The columns of `visibility`.
                VisibilityColumn
            },
            expected {
                /// One row of `visibility` as a fixture states it.
                VisibilityExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [],
            columns {
                /// The visibility: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// The declaration it is written on: the node `defines.id` gives the declaration.
                declaration Declaration: NodeId => Node;
                /// The visibility as written, its white space one space. Free text: the language owns the words.
                text Text: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the visibility is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
