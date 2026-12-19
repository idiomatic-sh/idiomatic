//! The `directive` relation: an instruction to the build tool that is written in a source file, by its kind and its text as the tool
//! reads it.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Directive;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Directive;
}

/// The declaration of `directive`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! directive {
    (@marker) => {
        /// `directive`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Directive;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Directive,
            row {
                /// One row of `directive`.
                DirectiveRow
            },
            column {
                /// The columns of `directive`.
                DirectiveColumn
            },
            expected {
                /// One row of `directive` as a fixture states it.
                DirectiveExpectedRow
            },
            class Literal,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The file it is in.
                file File: FileId => File;
                /// Where it is, as the language writes it.
                span Span: ByteSpan => Span;
                /// The directive's name as it is written, the word the language gives it. Free text: the language owns the words.
                kind Kind: Symbol => Symbol;
                /// Its argument text, as the build tool reads it. Free text: the words are the author's.
                text Text: Symbol => Symbol;
            }
        }
    };
}
