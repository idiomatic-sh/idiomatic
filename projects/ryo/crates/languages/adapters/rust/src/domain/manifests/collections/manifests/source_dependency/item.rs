//! The `source_dependency` relation of the language: each path a file writes that names what another file owns.

use crate::domain::links::types::Linked;
use ryo_language::ByteSpan;
use ryo_language::FileId;

/// The reader the `ryo_language::reads!` below binds the `source_dependency` relation's rows to.
pub(crate) struct SourceDependencyItem;

// The files are linked from what the parse left of each and what the manifests declared.
ryo_language::reads! {
    SourceDependencyItem => ryo_language::SourceDependency, manifests(Linked) |input, symbols, _kit, worker|
    model linked: &Linked = (Some(input.derived)) {
        each (linked.gaps.iter().zip(&linked.gap_files)) as gap_file {
            partial_at *gap_file.1, gap_file.0.to_string() => ryo_language::Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(FileId::from(link.source)),
                target: value(FileId::from(link.target)),
                span: value(ByteSpan::from(link)),
                written: value(worker.intern(symbols, ryo_language::NameText::from(&*link.written.0))),
            }
        }
    }
}
