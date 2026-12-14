//! The `filesystem_executable` relation: known POSIX executable-bit observations supplied at the input edge.

/// The declaration of `filesystem_executable`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! filesystem_executable {
    (@marker) => {
        /// `filesystem_executable`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct FilesystemExecutable;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FilesystemExecutable,
            row {
                /// One row of `filesystem_executable`.
                FilesystemExecutableRow
            },
            column {
                /// The columns of `filesystem_executable`.
                FilesystemExecutableColumn
            },
            expected {
                /// One row of `filesystem_executable` as a fixture states it.
                FilesystemExecutableExpectedRow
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
                /// Whether the observed POSIX mode intersects execute bits.
                executable Executable: Flag => Flag;
            }
        }
    };
}
