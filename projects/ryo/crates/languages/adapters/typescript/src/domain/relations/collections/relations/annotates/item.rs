//! TypeScript annotates rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::{NameFacts as _, WriteNameFacts as _};
use crate::domain::name_facts::service::NameFactsService;

/// Reads the `annotates` rows of one TypeScript file from its syntax tree.
pub(crate) struct AnnotatesItem<I>(core::marker::PhantomData<I>);

// The engine fills `annotates` from the walked file: every row of the file, once.
ryo_language::fills! {
    AnnotatesItem<I> => ryo_language::Annotates, file('f, TypeScriptFile<'f, I>) |file, words, rows, kit| {
        NameFactsService.writer(kit).annotates_rows(file, words, rows);
    }
}
