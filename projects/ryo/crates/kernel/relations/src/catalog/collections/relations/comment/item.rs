//! The `comment` relation: content without delimiters and the full source span.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Comment;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Comment;
}

/// The declaration of `comment`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! comment {
    (@marker) => {
        /// `comment`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Comment;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Comment,
            row {
                /// One row of `comment`.
                CommentRow
            },
            column {
                /// The columns of `comment`.
                CommentColumn
            },
            expected {
                /// One row of `comment` as a fixture states it.
                CommentExpectedRow
            },
            class Lexical,
            scope File,
            notes Unneeded,
            form Filled(Unique(Id)),
            size PerElement,
            keys [],
            columns {
                /// The comment: its file and where it starts.
                id Id: NodeId => Node;
                /// Its content, without the delimiters. Free text: the words of a comment are the author's.
                text Text: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where it is, delimiters included.
                span Span: ByteSpan => Span;
                /// Whether it is documentation by its language's own convention: a comment the language's tools read as the documentation of
                /// what follows it or of what encloses it, as each language's folder says. Lowered for every other comment, and for every comment
                /// of a language with no such convention.
                doc Doc: Flag => Flag;
            }
        }
    };
}
