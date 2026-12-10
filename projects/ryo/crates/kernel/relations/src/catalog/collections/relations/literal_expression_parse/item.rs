//! Typed source-carrier expression parse outcomes.
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// The optional literal-expression-parse relation.
#[derive(Clone, Copy, Debug)]
pub struct LiteralExpressionParse;

/// Declare the source carrier, dialect and syntactic outcome columns.
#[macro_export]
#[doc(hidden)]
macro_rules! literal_expression_parse {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item LiteralExpressionParse,
            row { /// One source-local expression parse outcome.
                LiteralExpressionParseRow },
            column { /// Columns of literal-expression-parse.
                LiteralExpressionParseColumn },
            expected { /// One independently expected expression parse outcome.
                LiteralExpressionParseExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// Existing original string-expression identity.
                id Id: NodeId => Node;
                /// Syntactic grammar.
                dialect Dialect: Symbol => Symbol;
                /// Parsed, malformed, or unavailable; independent of type position.
                outcome Outcome: Symbol => Symbol;
                /// Containing source file.
                file File: FileId => File;
                /// Full physical source-carrier range, including prefixes and quotes.
                span Span: ByteSpan => Span;
            }
        }
    };
}
literal_expression_parse!(row_types);
