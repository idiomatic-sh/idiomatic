//! The `scope` relation of the language: the module of a file, the modules, `impl`s, traits and functions in it, each with the scope that
//! encloses it; the module of the file encloses itself.

use crate::domain::file_view::interface::WriteScopes as _;
use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use ryo_language::{Dictionary, Rows, Scope, ScopeRow};

/// The reader implementing the `scope` relation's rows.
pub(crate) struct ScopeItem;

impl RustFill for ScopeItem {
    type Relation = Scope;
}

impl<I: ryo_language::Instruments, V: ReadFile, W> RustFillRows<ScopeItem>
    for FileViewService<I, V, W>
{
    ryo_language::fills! {
        method ScopeItem => view;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, _words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<ScopeRow>) {
            view.scope_rows(view.split(file), rows);
        }
    }
}
