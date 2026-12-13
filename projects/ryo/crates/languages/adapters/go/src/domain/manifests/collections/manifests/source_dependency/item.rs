//! The `source_dependency` relation of the language: each package a file imports that is a directory of Go files of its own module,
//! one row for each file of the package.

use crate::domain::links::interface::LinkProjection as _;
use crate::domain::manifests::types::ProjectData;
use ryo_language::{Missing, NameText, SourceDependency};

/// The reader the `project` contract hands the `source_dependency` relation to, which reads its rows from the repository's manifests.
pub(crate) struct SourceDependencyItem;

ryo_language::reads! {
    SourceDependencyItem => SourceDependency, manifests(ProjectData) |input, symbols|
    model linked: &crate::domain::links::types::Linked = (Some(&input.derived.linked)) {
        each (&linked.unresolved) as unresolved {
            partial_at unresolved.file, linked.cause_of(unresolved).0 => Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(link.source),
                target: value(link.target),
                span: value(linked.link_span(link)),
                written: value((input.derived.named)(symbols, NameText::from(link.written.0.as_ref()))),
            }
        }
    }
}
