//! An imported module whose absolute root belongs to the selected language release's standard library.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::StandardLibraryImport;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = StandardLibraryImport;
}

/// Declare one real import occurrence with its absolute imported path.
#[macro_export]
#[doc(hidden)]
macro_rules! standard_library_import {
    (@marker) => {
        /// Positive membership only. A complete empty answer proves no matching import;
        /// an unavailable answer remains Unknown to consumers.
        #[derive(Clone, Copy, Debug)]
        pub struct StandardLibraryImport;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item StandardLibraryImport,
            row { /// A module import recognized by the selected language catalog.
                StandardLibraryImportRow },
            column { /// Membership columns.
                StandardLibraryImportColumn },
            expected { /// Independently expected membership.
                StandardLibraryImportExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [],
            columns {
                /// The imported alias in the parser's actual syntax tree.
                occurrence Occurrence: NodeId => Node;
                /// The normalized absolute target, including any submodule suffix.
                target Target: Symbol => Symbol;
                /// The file containing the import occurrence.
                file File: FileId => File;
            }
        }
    };
}
