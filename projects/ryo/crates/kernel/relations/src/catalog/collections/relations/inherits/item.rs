//! The `inherits` relation: a base a type is declared to extend or implement, by the name it gives.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Inherits;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Inherits;
}

/// The declaration of `inherits`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! inherits {
    (@marker) => {
        /// `inherits`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Inherits;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Inherits,
            row {
                /// One row of `inherits`.
                InheritsRow
            },
            column {
                /// The columns of `inherits`.
                InheritsColumn
            },
            expected {
                /// One row of `inherits` as a fixture states it.
                InheritsExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Occurrence)),
            size PerElement,
            keys [Occurrence],
            columns {
                /// The base or contract: its file and where it starts.
                occurrence Occurrence: NodeId => Node;
                /// The declaration that inherits: its file and where it starts.
                declaration Declaration: NodeId => Node;
                /// The base or contract, as written.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the base or contract is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
