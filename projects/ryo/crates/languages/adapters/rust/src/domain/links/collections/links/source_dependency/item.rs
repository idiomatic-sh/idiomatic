//! The `source_dependency` relation of the language: each path a file writes that names what another file owns.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;

/// The reader the `ryo_language::reads!` below binds the `source_dependency` relation's rows to.
pub(crate) struct SourceDependencyItem;

// The files are linked from what the parse left of each and what the manifests declared.
ryo_language::reads! {
    SourceDependencyItem => ryo_language::SourceDependency, manifests(Linked) |input, symbols|
    model linked: Linked = (Some(LinksService.linked_in(input))) {
        each (linked.gaps.iter().zip(&linked.gap_files)) as gap_file {
            partial_at *gap_file.1, gap_file.0.to_string() => ryo_language::Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(LinksService.file_id(link.source)),
                target: value(LinksService.file_id(link.target)),
                span: value(LinksService.link_span(link)),
                written: value(ryo_language::SymbolTable::intern_derived(
                    &ryo_language::SymbolTableService,
                    symbols,
                    ryo_language::ByteSlice::from(&[][..]),
                    ryo_language::NameText::from(&*link.written.0),
                )),
            }
        }
    }
}
