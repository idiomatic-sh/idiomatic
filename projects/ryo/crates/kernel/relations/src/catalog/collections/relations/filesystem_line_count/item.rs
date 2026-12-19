//! The `filesystem_line_count` relation: how many lines each inventoried file holds, whatever kind of file it is.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FilesystemLineCount;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FilesystemLineCount;
}

/// The declaration of `filesystem_line_count`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! filesystem_line_count {
    (@marker) => {
        /// `filesystem_line_count`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct FilesystemLineCount;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FilesystemLineCount,
            row {
                /// One row of `filesystem_line_count`.
                FilesystemLineCountRow
            },
            column {
                /// The columns of `filesystem_line_count`.
                FilesystemLineCountColumn
            },
            expected {
                /// One row of `filesystem_line_count` as a fixture states it.
                FilesystemLineCountExpectedRow
            },
            class Engine,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerFile,
            keys [],
            columns {
                /// The file.
                path Path: FileId => File;
                /// Its lines, blank lines included; a last line with no line break counts.
                lines Lines: Integer => Number;
            }
        }
    };
}
