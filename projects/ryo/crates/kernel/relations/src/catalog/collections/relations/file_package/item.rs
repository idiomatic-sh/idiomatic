//! The `file_package` relation: the package each file of the repository belongs to, the innermost one whose directory holds it; the
//! language's `project` use case writes it.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FilePackage;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FilePackage;
}

/// The declaration of `file_package`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! file_package {
    (@marker) => {
        /// `file_package`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct FilePackage;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FilePackage,
            row {
                /// One row of `file_package`.
                FilePackageRow
            },
            column {
                /// The columns of `file_package`.
                FilePackageColumn
            },
            expected {
                /// One row of `file_package` as a fixture states it.
                FilePackageExpectedRow
            },
            class Manifest,
            scope Project,
            notes Unneeded,
            form Filled(Whole),
            size PerFile,
            keys [],
            columns {
                /// The file.
                path Path: FileId => File;
                /// The package: its manifest, relative to the repository root.
                package Package: FileId => File;
            }
        }
    };
}
