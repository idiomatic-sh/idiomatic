//! The `analyzed_source` relation of the language: each file whose imports were all examined.

use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::RowReaders;

/// Answers the `analyzed-source` rows of the repository's TypeScript manifests and files.
pub(crate) struct AnalyzedSourceItem<R>(pub(crate) core::marker::PhantomData<R>);

// Every file the parse noted is examined whole: an import it writes that names no file is the doubt of `source_dependency`.
ryo_language::reads! {
    AnalyzedSourceItem<R: RowReaders> => ryo_language::AnalyzedSource, manifests(Linked) |input, _symbols, _readers|
    model linked: Linked = (Some(input.derived)) {
        each (&linked.analyzed) as file {
            row { path: value(*file) }
        }
    }
}
