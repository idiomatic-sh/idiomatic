//! The `scope` relation, read from the HTML DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValues as _;
use crate::domain::walked_values::service::WalkedValuesService;
use ryo_language::Scope;

/// The item the engine's fill of the `scope` relation is registered on.
pub(crate) struct ScopeItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ScopeItem<I> => Scope, file('f, HtmlFile<'f, I>) |file, _words, rows, kit| {
        WalkedValuesService::new(kit).scope_rows(file, rows);
    }
}
