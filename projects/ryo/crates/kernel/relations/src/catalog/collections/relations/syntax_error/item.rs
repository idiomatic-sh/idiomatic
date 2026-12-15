//! The `syntax_error` relation: a diagnostic of the parser, kept beside the recovered tree.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::SyntaxError;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = SyntaxError;
}

/// The declaration of `syntax_error`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! syntax_error {
    (@marker) => {
        /// `syntax_error`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct SyntaxError;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item SyntaxError,
            row {
                /// One row of `syntax_error`.
                SyntaxErrorRow
            },
            column {
                /// The columns of `syntax_error`.
                SyntaxErrorColumn
            },
            expected {
                /// One row of `syntax_error` as a fixture states it.
                SyntaxErrorExpectedRow
            },
            class Structure,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The error: its file and where it is.
                id Id: NodeId => Node;
                /// The parser's message. Free text: the parser's sentence.
                message Message: Symbol => Symbol;
                /// The stage that reported this diagnostic.
                phase Phase: Symbol => Symbol;
                /// Whether semantic facts remain complete despite this diagnostic.
                impact Impact: Symbol => Symbol;
                /// The stable code owned by the language provider.
                code Code: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the error is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
