//! The `scope` relation of the language: the module of a file, and a function, a class, a lambda or a comprehension, each under the
//! scope that encloses it, the module's for the outermost; the module encloses itself.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::keyed_rows::service::KeyedRowsService;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `scope` rows of one Python file from its syntax tree.
pub(crate) struct ScopeItem;

ryo_language::fills! {
    ScopeItem => ryo_language::Scope, walk(PythonWalk) |file, words, rows| {
        LexicalFactsService.scope_rows(file, words, rows);
    }
    key(ryo_language::Column::Scope(ryo_language::ScopeColumn::Child)) |file, _words, key, rows| {
        KeyedRowsService.scope_rows_of(file, key, rows);
    }
}
