//! TypeScript `call_argument` rows: each argument of a call or `new`, by its place among the arguments.

use crate::domain::call_argument_reader::interface::CallArgumentReader as _;
use crate::domain::call_argument_reader::service::CallArgumentReaderService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;

/// Reads the `call-argument` rows of one TypeScript file from its syntax tree.
pub(crate) struct CallArgumentItem<I>(core::marker::PhantomData<I>);

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem<I> => ryo_language::CallArgument, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, words, rows, kit| {
        CallArgumentReaderService::new(kit, names).call_argument_rows(file, words, rows);
    }
}
