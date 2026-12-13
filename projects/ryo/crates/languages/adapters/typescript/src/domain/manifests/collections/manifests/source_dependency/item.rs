//! The `source_dependency` relation of the language: each module a file imports that is another file of the repository.

use crate::domain::links::interface::Links as _;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::{ProjectRows, RowReaders};
use crate::domain::packages::interface::ManifestSymbols as _;
use ryo_language::NameText;

/// Answers the `source-dependency` rows of the repository's TypeScript manifests and files.
pub(crate) struct SourceDependencyItem<R>(pub(crate) core::marker::PhantomData<fn() -> R>);

// The files are linked from the imports the parse noted of each and the project configurations the manifests declared. An import that
// names a file of the repository no file is makes the relation read in part at its file; a package, of the repository or outside it,
// is no row: `package_dependency` answers it.
ryo_language::reads! {
    SourceDependencyItem<R: RowReaders> => ryo_language::SourceDependency, manifests(ProjectRows<R>) |input, symbols|
    model linked: Linked = (Some(&input.derived.linked)) {
        each (&linked.unresolved) as unresolved {
            partial_at unresolved.file, input.derived.readers.links().cause_of(unresolved).0 => ryo_language::Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(link.source),
                target: value(link.target),
                span: value(input.derived.readers.links().link_span(link)),
                written: value(input.derived.readers.symbols().intern(symbols, NameText::from(link.written.0.as_ref()))),
            }
        }
    }
}
