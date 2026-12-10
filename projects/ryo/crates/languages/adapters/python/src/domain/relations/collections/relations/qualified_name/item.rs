//! The `qualified_name` relation of the language: statically resolved dotted names.

use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `qualified_name` rows of one Python file from its syntax tree.
pub(crate) struct QualifiedNameItem;

ryo_language::fills! {
    QualifiedNameItem => ryo_language::QualifiedName, walk(PythonWalk) |file, words, rows| {
        LexicalFactsService.qualified_name_rows(file, words, rows);
    }
}
