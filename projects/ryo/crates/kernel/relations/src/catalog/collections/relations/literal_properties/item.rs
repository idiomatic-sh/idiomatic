//! Primitive literal categories and limited parser-derived properties.

use crate::cells::types::{FileId, Flag, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// `literal-properties`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct LiteralProperties;

/// The declaration of `literal-properties`.
#[macro_export]
#[doc(hidden)]
macro_rules! literal_properties {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item LiteralProperties,
            row {
                /// One row of `literal-properties`.
                LiteralPropertiesRow
            },
            column {
                /// The columns of `literal-properties`.
                LiteralPropertiesColumn
            },
            expected {
                /// One row of `literal-properties` as a fixture states it.
                LiteralPropertiesExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The original primitive literal occurrence.
                id Id: NodeId => Node;
                /// One of integer, float, complex, boolean, string, bytes, null or ellipsis.
                kind Kind: Symbol => Symbol;
                /// True only for a parsed numeric zero.
                zero Zero: Flag => Flag;
                /// True only for an empty decoded string or bytes value.
                empty Empty: Flag => Flag;
                /// True only for the parsed `True` literal.
                boolean Boolean: Flag => Flag;
                /// The source file containing the occurrence.
                file File: FileId => File;
                /// The original source interval.
                span Span: ByteSpan => Span;
            }
        }
    };
}

literal_properties!(row_types);
