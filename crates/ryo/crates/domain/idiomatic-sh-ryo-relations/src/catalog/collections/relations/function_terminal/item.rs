//! Terminal behavior of function bodies.
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::ByteSpan;

#[derive(Clone, Copy, Debug)]
/// Basic terminal outcomes of function bodies.
pub struct FunctionTerminal;

#[macro_export]
#[doc(hidden)]
macro_rules! function_terminal {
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
function_terminal!(row_types);
