//! A canonical identifier occurrence retains its original source extent.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Identifier;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Identifier;
}

/// Declare lexical identity separately from source tokens and resolved names.
#[macro_export]
#[doc(hidden)]
macro_rules! identifier {
    (@marker) => {
        /// A lexical identifier, normalized according to its source language.
        #[derive(Clone, Copy, Debug)]
        pub struct Identifier;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Identifier,
            row { /// One lexical identifier occurrence.
                IdentifierRow },
            column { /// Canonical spelling and original source occurrence.
                IdentifierColumn },
            expected { /// Independently stated identifier occurrence.
                IdentifierExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The syntax occurrence carrying the identifier, not its raw token.
                id Id: NodeId => Node;
                /// Canonical lexical spelling. Dotted import identifiers retain their full path; no binding resolution is implied.
                name Name: Symbol => Symbol;
                /// The original source file.
                file File: FileId => File;
                /// The original identifier extent, before normalization.
                span Span: ByteSpan => Span;
            }
        }
    };
}
