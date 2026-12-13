//! The `analyzed_source` relation of the language: each file whose imports were all examined.

use crate::domain::manifests::types::ProjectData;
use ryo_language::AnalyzedSource;

/// The reader the `project` contract hands the `analyzed_source` relation to, which reads its rows from the repository's manifests.
pub(crate) struct AnalyzedSourceItem;

// Every Go file the parse noted is examined whole, but one in a module whose `go.mod` was refused: an import it writes that names no
// package is the doubt of `source_dependency`.
ryo_language::reads! {
    AnalyzedSourceItem => AnalyzedSource, manifests(ProjectData) |input, _symbols|
    model linked: &crate::domain::links::types::Linked = (Some(&input.derived.linked)) {
        each (&linked.analyzed) as file {
            row { path: value(*file) }
        }
    }
}
