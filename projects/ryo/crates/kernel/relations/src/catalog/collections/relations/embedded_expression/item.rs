//! Explicit provenance for an embedded expression, independent of macros.
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;
/// A parsed expression carried by another source element.
#[derive(Clone, Copy, Debug)]
pub struct EmbeddedExpression;
/// Declare embedded-expression provenance and source mapping.
#[macro_export]
#[doc(hidden)]
macro_rules! embedded_expression {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item EmbeddedExpression,
            row { /// One separately parsed expression.
                EmbeddedExpressionRow },
            column { /// Source carrier and semantic context.
                EmbeddedExpressionColumn },
            expected { /// Independently specified embedded provenance.
                EmbeddedExpressionExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Root)),
            size PerElement,
            keys [],
            columns {
                /// The parsed expression's root occurrence.
                root Root: NodeId => Node;
                /// The string or other source carrier.
                host Host: NodeId => Node;
                /// Language evaluation context, such as a deferred type expression.
                context Context: Symbol => Symbol;
                /// Precise content offsets or a whole-host diagnostic mapping.
                mapping Mapping: Symbol => Symbol;
                /// The physical source file.
                file File: FileId => File;
                /// The physical diagnostic extent of the parsed root.
                span Span: ByteSpan => Span;
            }
        }
    };
}
embedded_expression!(row_types);
