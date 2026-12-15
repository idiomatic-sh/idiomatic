//! Parser-decoded literal text fragments inside interpolated strings.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::InterpolatedStringLiteral;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = InterpolatedStringLiteral;
}

/// The declaration of `interpolated-string-literal`.
#[macro_export]
#[doc(hidden)]
macro_rules! interpolated_string_literal {
    (@marker) => {
        /// `interpolated-string-literal`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct InterpolatedStringLiteral;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item InterpolatedStringLiteral,
            row { /// One decoded literal fragment and its owning interpolated string.
                InterpolatedStringLiteralRow },
            column { /// The columns of `interpolated-string-literal`.
                InterpolatedStringLiteralColumn },
            expected { /// One row of `interpolated-string-literal` as a fixture states it.
                InterpolatedStringLiteralExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The literal element occurrence.
                id Id: NodeId => Node;
                /// The nearest interpolated string that owns the fragment.
                owner Owner: NodeId => Node;
                /// The parser-decoded fragment text.
                value Value: Symbol => Symbol;
                /// The source file containing the fragment.
                file File: FileId => File;
                /// The original source interval of the fragment.
                span Span: ByteSpan => Span;
            }
        }
    };
}
