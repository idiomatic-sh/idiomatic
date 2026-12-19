//! The `analyzed_source` relation of the language: each Python file whose imports were all examined.

use crate::domain::links::types::Linked;

/// Answers the `analyzed-source` rows of the repository's Python manifests and files.
pub(crate) struct AnalyzedSourceItem;

// Every Python file the parse noted is examined whole: an import it writes that names no file is the doubt of `source_dependency`.
ryo_language::reads! {
    AnalyzedSourceItem => ryo_language::AnalyzedSource, manifests(Linked) |input, _symbols|
    model linked: Linked = (Some(input.derived)) {
        each (&linked.analyzed) as file {
            row { path: value(*file) }
        }
    }
}
