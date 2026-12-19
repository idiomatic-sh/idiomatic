//! Basic expression type classifications.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ExpressionType;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ExpressionType;
}

#[macro_export]
#[doc(hidden)]
macro_rules! expression_type {
    (@marker) => {
        /// Basic parser-derived expression type classifications.
        #[derive(Clone, Copy, Debug)]
        pub struct ExpressionType;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item ExpressionType,
            row {
                /// One basic expression type classification.
                ExpressionTypeRow
            },
            column {
                /// Columns of `expression-type`.
                ExpressionTypeColumn
            },
            expected {
                /// Expected `expression-type` row.
                ExpressionTypeExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [Id],
            columns {
                /// Original expression node.
                id Id: NodeId => Node;
                /// `atom`, `union`, `unknown` or `type-error`.
                resolution Resolution: Symbol => Symbol;
                /// One of boolean, integer, float, complex, string, bytes, null, ellipsis, dict, list, set, tuple, generator; empty for unknown or type-error.
                type_ Type: Symbol => Symbol;
                /// Containing file.
                file File: FileId => File;
                /// Original expression span.
                span Span: ByteSpan => Span;
            }
        }
    };
}
