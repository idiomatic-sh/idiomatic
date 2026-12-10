//! Decoded byte-string literals, independent of their source spelling.
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;
/// Optional decoded byte-string literals.
#[derive(Clone, Copy, Debug)]
pub struct BytesLiteral;
/// The declaration of `bytes-literal`.
#[macro_export]
#[doc(hidden)]
macro_rules! bytes_literal {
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
bytes_literal!(row_types);
