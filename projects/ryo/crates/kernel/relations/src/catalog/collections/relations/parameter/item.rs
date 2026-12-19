//! The `parameter` relation: a parameter of a function, method or closure.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::Parameter;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = Parameter;
}

/// The declaration of `parameter`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! parameter {
    (@marker) => {
        /// `parameter`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct Parameter;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item Parameter,
            row {
                /// One row of `parameter`.
                ParameterRow
            },
            column {
                /// The columns of `parameter`.
                ParameterColumn
            },
            expected {
                /// One row of `parameter` as a fixture states it.
                ParameterExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// The parameter: its file and where it starts.
                id Id: NodeId => Node;
                /// How it takes its argument.
                kind Kind: ParameterKind => Symbol($crate::terms::types::Symbol::from);
                /// What it is in the language's own words.
                refinement Refinement: Symbol => Symbol;
                /// The name, as written.
                name Name: Symbol => Symbol;
                /// Its place in the declaration, from zero.
                ordinal Ordinal: Integer => Number;
                /// The callable: its file and where it starts.
                owner Owner: NodeId => Node;
                /// The file it is in.
                file File: FileId => File;
                /// Where the parameter is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
