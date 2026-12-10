//! The `source_dependency` relation of the language: each package a file imports that is a directory of Go files of its own module,
//! one row for each file of the package.

use crate::domain::go_names::interface::GoNames as _;
use crate::domain::go_names::service::GoNamesService;
use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use ryo_language::{Missing, NameText, SourceDependency};

/// The reader the `project` contract hands the `source_dependency` relation to, which reads its rows from the repository's manifests.
pub(crate) struct SourceDependencyItem;

ryo_language::reads! {
    SourceDependencyItem => SourceDependency, manifests(Linked) |input, symbols|
    model linked: Linked = (Some(input.derived.clone())) {
        each (&linked.unresolved) as unresolved {
            partial_at unresolved.file, LinksService.cause_of(unresolved).0 => Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(link.source),
                target: value(link.target),
                span: value(LinksService.link_span(link)),
                written: value(GoNamesService.named_symbol(symbols, NameText::from(link.written.0.as_ref()))),
            }
        }
    }
}
