//! The `inherits` relation: a base a type is declared to extend or implement, by the name it gives.

use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// `inherits`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct Inherits;

/// The declaration of `inherits`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! inherits {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Inherits,
            row {
                /// One row of `inherits`.
                InheritsRow
            },
            column {
                /// The columns of `inherits`.
                InheritsColumn
            },
            expected {
                /// One row of `inherits` as a fixture states it.
                InheritsExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [Occurrence],
            columns {
                /// The base or contract: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// The declaration that inherits: its file and where it starts.
                declaration Declaration: NodeId => Node;
                /// The base or contract, as written.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the base or contract is.
                span Span: ByteSpan => Span;
            }
        }
    };
}

inherits!(row_types);
