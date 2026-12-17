//! The `source_dependency` relation of the language: each module a file imports that is another file of the repository.

use crate::domain::links::types::Cause;
use crate::domain::links::types::Linked;
use ryo_language::ByteSpan;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::SourceDependency;

/// Answers the `source-dependency` rows of the repository's TypeScript manifests and files.
pub(crate) struct SourceDependencyItem;

// The files are linked from the imports the parse noted of each and the project configurations the manifests declared. An import that
// names a file of the repository no file is makes the relation read in part at its file; a package, of the repository or outside it,
// is no row: `package_dependency` answers it.
ryo_language::reads! {
    SourceDependencyItem => SourceDependency, manifests(Linked) |input, symbols, _kit, worker|
    model linked: Linked = (Some(input.derived.clone())) {
        each (&linked.unresolved) as unresolved {
            partial_at unresolved.file, Cause::from(unresolved).0 => Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(link.source),
                target: value(link.target),
                span: value(ByteSpan::from(link)),
                written: value(worker.intern(symbols, NameText::from(link.written.0.as_ref()))),
            }
        }
    }
}
