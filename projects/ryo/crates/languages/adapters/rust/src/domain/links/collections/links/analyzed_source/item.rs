//! The `analyzed_source` relation of the language: each source file whose written paths were all examined.

use crate::domain::links::interface::Links as _;
use crate::domain::links::types::{Linked, ProjectRows};
use crate::domain::manifests::interface::RowReaders;

/// The reader the `ryo_language::reads!` below binds the `analyzed_source` relation's rows to.
pub(crate) struct AnalyzedSourceItem<R>(pub(crate) core::marker::PhantomData<R>);

// A file no crate root reaches is truly not analyzed: its absence from the rows is the answer, not a doubt. The files are linked from what the parse left of each and what the manifests declared.
ryo_language::reads! {
    AnalyzedSourceItem<R: RowReaders> => ryo_language::AnalyzedSource, manifests(ProjectRows<R>) |input, _symbols|
    model linked: Linked = (Some(&input.derived.facts)) {
        given links = input.derived.readers.links();
        each (linked.gaps.iter().zip(&linked.gap_files)) as gap_file {
            partial_at *gap_file.1, gap_file.0.to_string() => ryo_language::Missing::Any;
        }
        each (&linked.analyzed) as place {
            row { path: value(links.file_id(*place)) }
        }
    }
}
