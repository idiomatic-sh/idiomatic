//! The `syntax_child` relation: an edge of the syntax tree, ordered under its parent.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::SyntaxChild;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = SyntaxChild;
}

/// The declaration of `syntax_child`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! syntax_child {
    (@marker) => {
        /// `syntax_child`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct SyntaxChild;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item SyntaxChild,
            row {
                /// One row of `syntax_child`.
                SyntaxChildRow
            },
            column {
                /// The columns of `syntax_child`.
                SyntaxChildColumn
            },
            expected {
                /// One row of `syntax_child` as a fixture states it.
                SyntaxChildExpectedRow
            },
            class Structure,
            scope File,
            notes Unneeded,
            form NodeTable { extent Own; Parent => Parent, Child => Id, Ordinal => Ordinal, Field => Field, File => File },
            columns {
                /// The parent node: its file and where it starts.
                parent Parent: NodeId => Node;
                /// The child, a node or a token: its file and where it starts.
                child Child: NodeId => Node;
                /// The child's place under the parent, from zero.
                ordinal Ordinal: Integer => Number;
                /// The child's role under the parent, in the language's own vocabulary of roles.
                field Field: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}
