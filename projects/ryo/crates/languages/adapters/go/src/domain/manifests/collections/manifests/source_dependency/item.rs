//! The `source_dependency` relation of the language: each package a file imports that is a directory of Go files of its own module,
//! one row for each file of the package.

use crate::domain::links::types::Linked;
use crate::domain::modules::types::Cause;
use ryo_language::ByteSpan;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::SourceDependency;
/// The reader the `project` contract hands the `source_dependency` relation to, which reads its rows from the repository's manifests.
pub(crate) struct SourceDependencyItem;

ryo_language::reads! {
    SourceDependencyItem => SourceDependency, manifests(Linked) |input, symbols, _kit, worker|
    model linked: &Linked = (Some(input.derived)) {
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
