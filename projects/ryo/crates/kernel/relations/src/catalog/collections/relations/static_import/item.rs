//! The `static_import` relation: a name an import brings into scope.

use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

/// `static_import`, one item of the `relations` collection.
#[derive(Clone, Copy, Debug)]
pub struct StaticImport;

/// The declaration of `static_import`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! static_import {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item StaticImport,
            row {
                /// One row of `static_import`.
                StaticImportRow
            },
            column {
                /// The columns of `static_import`.
                StaticImportColumn
            },
            expected {
                /// One row of `static_import` as a fixture states it.
                StaticImportExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [],
            columns {
                /// The import: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// What encloses it: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The name bound.
                binding Binding: Symbol => Symbol;
                /// The path imported, normalized.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the import is.
                span Span: ByteSpan => Span;
            }
        }
    };
}

static_import!(row_types);
