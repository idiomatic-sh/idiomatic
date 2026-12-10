//! The `binding_resolution` relation of the language: binding events resolving each read in Python control flow.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `binding_resolution` rows of one Python file from its syntax tree.
pub(crate) struct BindingResolutionItem;

ryo_language::fills! {
    BindingResolutionItem => ryo_language::BindingResolution, walk(PythonWalk) |file, words, rows| {
        BindingFactsService.binding_resolution_rows(file, words, rows);
    }
}
