//! The `filesystem_file` relation: one row for each file the run inventories, whatever kind of file it is.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FilesystemFile;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FilesystemFile;
}

/// The declaration of `filesystem_file`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! filesystem_file {
    (@marker) => {
        /// `filesystem_file`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct FilesystemFile;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FilesystemFile,
            row {
                /// One row of `filesystem_file`.
                FilesystemFileRow
            },
            column {
                /// The columns of `filesystem_file`.
                FilesystemFileColumn
            },
            expected {
                /// One row of `filesystem_file` as a fixture states it.
                FilesystemFileExpectedRow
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
            }
        }
    };
}
