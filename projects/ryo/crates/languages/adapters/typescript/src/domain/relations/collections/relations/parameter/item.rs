//! TypeScript parameter rows.

use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::name_facts::interface::{NameFacts as _, WriteNameFacts as _};
use crate::domain::name_facts::service::NameFactsService;

/// Reads the `parameter` rows of one TypeScript file from its syntax tree.
pub(crate) struct ParameterItem<I>(core::marker::PhantomData<I>);

// The engine fills `parameter` from the walked file: every row of the file, once.
ryo_language::fills! {
    ParameterItem<I> => ryo_language::Parameter, walk(TypeScriptWalk<I>) |file, words, rows, kit| {
        NameFactsService.writer(kit).parameter_rows(file, words, rows);
    }
}
