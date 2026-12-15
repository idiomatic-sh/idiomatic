//! The `mapping` relation: one row for each mapping of a data document.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Mapping;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Mapping;
}

/// The declaration of `mapping`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! mapping {
    (@marker) => {
        /// `mapping`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Mapping;
    };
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
                kind Kind: MappingKind => Symbol($crate::terms::types::Symbol::from);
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
