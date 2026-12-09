//! The `impl_block` relation: an inherent or trait implementation block, with its self type and kind (`"inherent"` or `"trait"`).

use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// `impl_block`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct ImplBlock;

/// The declaration of `impl_block`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! impl_block {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item ImplBlock,
            row {
                /// One row of `impl_block`.
                ImplBlockRow
            },
            column {
                /// The columns of `impl_block`.
                ImplBlockColumn
            },
            expected {
                /// One row of `impl_block` as a fixture states it.
                ImplBlockExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Unique(Id)),
            size PerElement,
            keys [Id],
            columns {
                /// The impl block: its file and where it starts.
                id Id: NodeId => Node;
                /// The type being implemented on, as written.
                self_type SelfType: Symbol => Symbol;
                /// Whether the impl block is `"inherent"` or `"trait"` (implemented trait path is in `inherits`).
                kind Kind: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the impl block is.
                span Span: ByteSpan => Span;
            }
        }
    };
}

impl_block!(row_types, @for ImplBlock;);
