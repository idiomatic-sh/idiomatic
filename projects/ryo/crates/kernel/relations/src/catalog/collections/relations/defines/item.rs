//! The `defines` relation: a name a file declares or brings in, under its shared kind, with the language's own refinement.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Defines;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Defines;
}

/// The declaration of `defines`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! defines {
    (@marker) => {
        /// `defines`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Defines;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Defines,
            row {
                /// One row of `defines`.
                DefinesRow
            },
            column {
                /// The columns of `defines`.
                DefinesColumn
            },
            expected {
                /// One row of `defines` as a fixture states it.
                DefinesExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The declaration: its file and where it starts.
                id Id: NodeId => Node;
                /// What it declares, from the shared closed set.
                kind Kind: DeclarationKind => Symbol($crate::terms::types::Symbol::from);
                /// What it is in the language's own words.
                refinement Refinement: Symbol => Symbol;
                /// The name, as written.
                name Name: Symbol => Symbol;
                /// What encloses it: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The file it is in.
                file File: FileId => File;
                /// Where the name is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
