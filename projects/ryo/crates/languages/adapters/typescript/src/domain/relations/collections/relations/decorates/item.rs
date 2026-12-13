//! TypeScript decorates rows.

use crate::domain::decorations::interface::Decorations as _;
use crate::domain::decorations::service::DecorationsService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(crate) struct DecoratesItem<I>(core::marker::PhantomData<I>);

// The engine fills `decorates` from the walked file: every row of the file, once.
ryo_language::fills! {
    DecoratesItem<I> => ryo_language::Decorates, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, words, rows, kit| {
        DecorationsService::new(kit, names).decorates_rows(file, words, rows);
    }
}
