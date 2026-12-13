//! TypeScript scope rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::scopes::interface::WriteScopes as _;
use crate::domain::scopes::service::ScopesService;

/// Reads the `scope` rows of one TypeScript file from its syntax tree.
pub(crate) struct ScopeItem<I>(core::marker::PhantomData<I>);

// The engine fills `scope` from the walked file: every row of the file, once.
ryo_language::fills! {
    ScopeItem<I> => ryo_language::Scope, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, _words, rows, kit| {
        ScopesService::new(kit, names).scope_rows(file, rows);
    }
}
