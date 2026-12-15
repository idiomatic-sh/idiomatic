//! Decoded byte-string literals, independent of their source spelling.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::BytesLiteral;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = BytesLiteral;
}

/// The declaration of `bytes-literal`.
#[macro_export]
#[doc(hidden)]
macro_rules! bytes_literal {
    (@marker) => {
        /// Optional decoded byte-string literals.
        #[derive(Clone, Copy, Debug)]
        pub struct BytesLiteral;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item BytesLiteral,
            row { /// One decoded byte-string literal.
                BytesLiteralRow },
            column { /// The columns of `bytes-literal`.
                BytesLiteralColumn },
            expected { /// Independently expected decoded bytes.
                BytesLiteralExpectedRow },
            class Literal,
            scope File,
            notes Unneeded,
            form Filled(Unique(Occurrence)),
            size PerElement,
            keys [],
            columns {
                /// The literal occurrence, including adjacent joined pieces.
                occurrence Occurrence: NodeId => Node;
                /// The enclosing scope, as for `string-literal`.
                owner Owner: NodeId => Node;
                /// Canonical lowercase hexadecimal: exactly two digits per decoded octet.
                /// Empty bytes have an empty value; this is not source spelling or Unicode text.
                hex_value HexValue: Symbol => Symbol;
                /// The containing source file.
                file File: FileId => File;
                /// The full literal source interval, including quotes and adjacent pieces.
                span Span: ByteSpan => Span;
            }
        }
    };
}
