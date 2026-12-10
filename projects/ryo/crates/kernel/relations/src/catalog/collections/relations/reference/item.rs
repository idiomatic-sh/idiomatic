//! The `reference` relation: a name used where it is not declared.

use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// `reference`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct Reference;

/// The declaration of `reference`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! reference {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Reference,
            row {
                /// One row of `reference`.
                ReferenceRow
            },
            column {
                /// The columns of `reference`.
                ReferenceColumn
            },
            expected {
                /// One row of `reference` as a fixture states it.
                ReferenceExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Unique(Occurrence)),
            size PerElement,
            keys [Occurrence],
            columns {
                /// The use: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// What encloses it: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The name used.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the use is.
                span Span: ByteSpan => Span;
            }
        }
    };
}

reference!(row_types);
