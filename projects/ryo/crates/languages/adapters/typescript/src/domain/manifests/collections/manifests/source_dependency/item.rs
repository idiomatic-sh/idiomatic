//! The `source_dependency` relation of the language: each module a file imports that is another file of the repository.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use ryo_language::{ByteSlice, NameText, SymbolTable as _, SymbolTableService};

/// Answers the `source-dependency` rows of the repository's TypeScript manifests and files.
pub(crate) struct SourceDependencyItem;

// The files are linked from the imports the parse noted of each and the project configurations the manifests declared. An import that
// names a file of the repository no file is makes the relation read in part at its file; a package, of the repository or outside it,
// is no row: `package_dependency` answers it.
ryo_language::reads! {
    SourceDependencyItem => ryo_language::SourceDependency, manifests(Linked) |input, symbols|
    model linked: Linked = (Some(LinksService.linked_in(input))) {
        each (&linked.unresolved) as unresolved {
            partial_at unresolved.file, LinksService.cause_of(unresolved).0 => ryo_language::Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(link.source),
                target: value(link.target),
                span: value(LinksService.link_span(link)),
                written: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(link.written.0.as_ref()))),
            }
        }
    }
}
