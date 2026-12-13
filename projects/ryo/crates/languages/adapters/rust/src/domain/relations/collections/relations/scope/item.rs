//! The `scope` relation of the language: the module of a file, the modules, `impl`s, traits and functions in it, each with the scope that
//! encloses it; the module of the file encloses itself.

use crate::domain::file_view::interface::{FileView as _, RustFill};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::RustFile;
use crate::domain::scopes::interface::{Scopes as _, WriteScopes as _};
use crate::domain::scopes::service::ScopesService;
use ryo_language::{Dictionary, Rows, Scope, ScopeRow};

/// The reader implementing the `scope` relation's rows.
pub(crate) struct ScopeItem;

impl RustFill for ScopeItem {
    type Relation = Scope;

    ryo_language::fills! {
        method ScopeItem, kit;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, _words: &mut Dictionary<impl ryo_language::Instruments>, rows: &mut impl Rows<ScopeRow>) {
            ScopesService.writer(kit).scope_rows(FileViewService.split(file), rows);
        }
    }
}
