//! Supported parser-derived constant-expression equivalence classes.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ConstantKey;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ConstantKey;
}

/// The declaration of `constant-key`.
#[macro_export]
#[doc(hidden)]
macro_rules! constant_key {
    (@marker) => {
        /// `constant-key`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct ConstantKey;
    };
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
