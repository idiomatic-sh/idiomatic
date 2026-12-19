//! Terminal behavior of function bodies.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FunctionTerminal;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FunctionTerminal;
}

#[macro_export]
#[doc(hidden)]
macro_rules! function_terminal {
    (@marker) => {
        /// Basic terminal outcomes of function bodies.
        #[derive(Clone, Copy, Debug)]
        pub struct FunctionTerminal;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FunctionTerminal,
            row {
                /// One function terminal outcome.
                FunctionTerminalRow
            },
            column {
                /// Columns of `function-terminal`.
                FunctionTerminalColumn
            },
            expected {
                /// Expected `function-terminal` row.
                FunctionTerminalExpectedRow
            },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Id)),
            size PerElement,
            keys [],
            columns {
                /// Function or async-function syntax node.
                id Id: NodeId => Node;
                /// `implicit`, `raise`, `return-or-raise`, or `conditional-return`.
                outcome Outcome: Symbol => Symbol;
                /// Containing file.
                file File: FileId => File;
                /// Function definition span.
                span Span: ByteSpan => Span;
            }
        }
    };
}
