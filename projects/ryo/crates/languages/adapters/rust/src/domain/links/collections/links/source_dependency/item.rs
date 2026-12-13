//! The `source_dependency` relation of the language: each path a file writes that names what another file owns.

use crate::domain::links::interface::Links as _;
use crate::domain::links::types::{Linked, ProjectRows};
use crate::domain::manifests::interface::RowReaders;
use crate::domain::packages::interface::Packages as _;

/// The reader the `ryo_language::reads!` below binds the `source_dependency` relation's rows to.
pub(crate) struct SourceDependencyItem<R>(pub(crate) core::marker::PhantomData<R>);

// The files are linked from what the parse left of each and what the manifests declared.
ryo_language::reads! {
    SourceDependencyItem<R: RowReaders> => ryo_language::SourceDependency, manifests(ProjectRows<R>) |input, symbols|
    model linked: Linked = (Some(&input.derived.facts)) {
        given packages = input.derived.readers.packages();
        given links = input.derived.readers.links();
        each (linked.gaps.iter().zip(&linked.gap_files)) as gap_file {
            partial_at *gap_file.1, gap_file.0.to_string() => ryo_language::Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(links.file_id(link.source)),
                target: value(links.file_id(link.target)),
                span: value(links.link_span(link)),
                written: value(packages.named(symbols, ryo_language::NameText::from(&*link.written.0))),
            }
        }
    }
}
