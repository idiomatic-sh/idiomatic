//! The `semantic_syntax` relation: a node or a token of the syntax tree, whitespace and comments included.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::SemanticSyntax;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = SemanticSyntax;
}

/// The declaration of `semantic_syntax`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! semantic_syntax {
    (@marker) => {
        /// `semantic_syntax`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct SemanticSyntax;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item SemanticSyntax,
            row {
                /// One row of `semantic_syntax`.
                SemanticSyntaxRow
            },
            column {
                /// The columns of `semantic_syntax`.
                SemanticSyntaxColumn
            },
            expected {
                /// One row of `semantic_syntax` as a fixture states it.
                SemanticSyntaxExpectedRow
            },
            class Structure,
            scope File,
            notes Unneeded,
            form NodeTable { extent Embedded; Id => Id, Kind => Kind, Text => Text, File => File, Span => Span },
            columns {
                /// The element: its file and where it starts.
                id Id: NodeId => Node;
                /// What it is, in the language's own words.
                kind Kind: Symbol => Symbol;
                /// A token's exact text; nothing for a node. Source text: the token as it is in the file.
                text Text: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where it is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
