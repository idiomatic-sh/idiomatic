//! The `function` relation: one row for each function declaration of a file.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Function;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Function;
}

/// The declaration of `function`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! function {
    (@marker) => {
        /// `function`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Function;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Function,
            row {
                /// One row of `function`.
                FunctionRow
            },
            column {
                /// The columns of `function`.
                FunctionColumn
            },
            expected {
                /// One row of `function` as a fixture states it.
                FunctionExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Unique(Id)),
            size PerElement,
            keys [Id],
            columns {
                /// The function: its file and where it starts.
                id Id: NodeId => Node;
                /// Its name.
                name Name: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where it is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
