//! TypeScript `call_argument` rows: each argument of a call or `new`, by its place among the arguments.

use crate::domain::call_argument_reader::interface::CallArgumentReader as _;
use crate::domain::call_argument_reader::service::CallArgumentReaderService;
use crate::domain::file_view::types::TypeScriptWalk;

/// Reads the `call-argument` rows of one TypeScript file from its syntax tree.
pub(crate) struct CallArgumentItem;

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem => ryo_language::CallArgument, walk(TypeScriptWalk) |file, words, rows, kit| {
        CallArgumentReaderService::new(kit).call_argument_rows(file, words, rows);
    }
}
