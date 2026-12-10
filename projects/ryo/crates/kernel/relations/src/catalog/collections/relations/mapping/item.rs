//! The `mapping` relation: one row for each mapping of a data document.

use crate::cells::types::{FileId, Integer, NodeId};
use crate::terms::types::MappingKind;

/// `mapping`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct Mapping;

/// The declaration of `mapping`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! mapping {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Mapping,
            row {
                /// One row of `mapping`.
                MappingRow
            },
            column {
                /// The columns of `mapping`.
                MappingColumn
            },
            expected {
                /// One row of `mapping` as a fixture states it.
                MappingExpectedRow
            },
            class Keyed,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The mapping: its file and where it starts.
                id Id: NodeId => Node;
                /// How it is written.
                kind Kind: MappingKind => Symbol(term_symbol);
                /// Its place in a sequence of mappings, otherwise zero.
                ordinal Ordinal: Integer => Number;
                /// The entry or sequence element that holds it: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}

mapping!(row_types);
