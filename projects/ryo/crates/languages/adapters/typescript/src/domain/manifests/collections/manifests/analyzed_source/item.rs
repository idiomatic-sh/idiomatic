//! The `analyzed_source` relation of the language: each file whose imports were all examined.

use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::{ProjectRows, RowReaders};

/// Answers the `analyzed-source` rows of the repository's TypeScript manifests and files.
pub(crate) struct AnalyzedSourceItem<R>(pub(crate) core::marker::PhantomData<fn() -> R>);

// Every file the parse noted is examined whole: an import it writes that names no file is the doubt of `source_dependency`.
ryo_language::reads! {
    AnalyzedSourceItem<R: RowReaders> => ryo_language::AnalyzedSource, manifests(ProjectRows<R>) |input, _symbols|
    model linked: Linked = (Some(&input.derived.linked)) {
        each (&linked.analyzed) as file {
            row { path: value(*file) }
        }
    }
}
