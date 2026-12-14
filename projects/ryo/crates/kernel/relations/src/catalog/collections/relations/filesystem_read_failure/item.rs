//! The `filesystem_read_failure` relation: primary inventoried paths the input edge could not read.

/// The member whose columns this entry names and whose rows it encodes.
pub(super) struct Declaration;

impl crate::catalog::collections::relations::interface::RelationDeclaration for Declaration {
    type Item = crate::catalog::types::FilesystemReadFailure;
}

/// The declaration of `filesystem_read_failure`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! filesystem_read_failure {
    (@marker) => {
        /// `filesystem_read_failure`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct FilesystemReadFailure;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FilesystemReadFailure,
            row {
                /// One row of `filesystem_read_failure`.
                FilesystemReadFailureRow
            },
            column {
                /// The columns of `filesystem_read_failure`.
                FilesystemReadFailureColumn
            },
            expected {
                /// One row of `filesystem_read_failure` as a fixture states it.
                FilesystemReadFailureExpectedRow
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
                /// The original input-edge failure detail.
                detail Detail: Symbol => Symbol;
                /// The genuine zero-length file origin, independent of source availability.
                span Span: ByteSpan => Span;
            }
        }
    };
}
