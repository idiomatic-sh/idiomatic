//! The `analyzed_source` relation of the language: each source file whose written paths were all examined.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;

/// The reader the `ryo_language::reads!` below binds the `analyzed_source` relation's rows to.
pub(crate) struct AnalyzedSourceItem;

// A file no crate root reaches is truly not analyzed: its absence from the rows is the answer, not a doubt. The files are linked from what the parse left of each and what the manifests declared.
ryo_language::reads! {
    AnalyzedSourceItem => ryo_language::AnalyzedSource, manifests(Linked) |input, _symbols|
    model linked: Linked = (Some(LinksService.linked_in(input))) {
        each (linked.gaps.iter().zip(&linked.gap_files)) as gap_file {
            partial_at *gap_file.1, gap_file.0.to_string() => ryo_language::Missing::Any;
        }
        each (&linked.analyzed) as place {
            row { path: value(LinksService.file_id(*place)) }
        }
    }
}
