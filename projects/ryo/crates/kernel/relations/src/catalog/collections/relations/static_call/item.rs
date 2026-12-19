//! The `static_call` relation: a call of a path written out, by the path it names.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::StaticCall;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = StaticCall;
}

/// The declaration of `static_call`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! static_call {
    (@marker) => {
        /// `static_call`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct StaticCall;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item StaticCall,
            row {
                /// One row of `static_call`.
                StaticCallRow
            },
            column {
                /// The columns of `static_call`.
                StaticCallColumn
            },
            expected {
                /// One row of `static_call` as a fixture states it.
                StaticCallExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Unique(Occurrence)),
            size PerElement,
            keys [],
            columns {
                /// The call: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// What encloses it: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The callee, normalized.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the callee is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
