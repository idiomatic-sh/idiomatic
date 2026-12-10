//! Supported parser-derived constant-expression equivalence classes.

use crate::cells::types::{FileId, NodeId};
use ryo_table::ByteSpan;

/// `constant-key`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct ConstantKey;

/// The declaration of `constant-key`.
#[macro_export]
#[doc(hidden)]
macro_rules! constant_key {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item ConstantKey,
            row {
                /// One row of `constant-key`.
                ConstantKeyRow
            },
            column {
                /// The columns of `constant-key`.
                ConstantKeyColumn
            },
            expected {
                /// One row of `constant-key` as a fixture states it.
                ConstantKeyExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [Id],
            columns {
                /// An original supported constant-expression occurrence.
                id Id: NodeId => Node;
                /// Its original canonical representative, collision-checked structurally.
                key Key: NodeId => Node;
                /// The source file containing the occurrence.
                file File: FileId => File;
                /// The original source interval.
                span Span: ByteSpan => Span;
            }
        }
    };
}

constant_key!(row_types);
