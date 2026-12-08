//! Basic expression type classifications.
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

#[derive(Clone, Copy, Debug)]
/// Basic parser-derived expression type classifications.
pub struct ExpressionType;

#[macro_export]
#[doc(hidden)]
macro_rules! expression_type {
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
expression_type!(row_types);
