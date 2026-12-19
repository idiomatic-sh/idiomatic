//! The `analyzed_source` relation of the language: each file whose imports were all examined.

use crate::domain::links::types::Linked;
use ryo_language::AnalyzedSource;

/// Answers the `analyzed-source` rows of the repository's TypeScript manifests and files.
pub(crate) struct AnalyzedSourceItem;

// Every file the parse noted is examined whole: an import it writes that names no file is the doubt of `source_dependency`.
ryo_language::reads! {
    AnalyzedSourceItem => AnalyzedSource, manifests(Linked) |input, _symbols, _kit, _worker|
    model linked: Linked = (Some(input.derived.clone())) {
        each (&linked.analyzed) as file {
            row { path: value(*file) }
        }
    }
}
