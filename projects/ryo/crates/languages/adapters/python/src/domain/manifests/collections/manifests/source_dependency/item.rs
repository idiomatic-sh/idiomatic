//! The `source_dependency` relation of the language: each import a Python file writes that names a module another file of the
//! repository is.

use crate::domain::links::types::Linked;
use crate::types::{ManifestSymbols as _, PythonSemantics};

/// Answers the `source-dependency` rows of the repository's Python manifests and files.
pub(crate) struct SourceDependencyItem;

// The files are linked from the imports the parse noted of each and the packages the manifests declared. An import that names a module
// of the repository no file is makes the relation read in part at its file; an import of a module outside the repository is no row.
ryo_language::reads! {
    SourceDependencyItem => ryo_language::SourceDependency, manifests(Linked) |input, symbols|
    model linked: Linked = (Some(input.derived)) {
        each (&linked.unresolved) as unresolved {
            partial_at unresolved.file, unresolved.cause.0.as_ref() => ryo_language::Missing::Any;
        }
        each (&linked.dependencies) as link {
            row {
                source: value(link.source),
                target: value(link.target),
                span: value(ryo_language::ByteSpan { start:link.start,end:link.end }),
                written: value(ryo_language::SymbolTable::intern_derived(&PythonSemantics::TABLE, symbols, ryo_language::ByteSlice::from(&[][..]), ryo_language::NameText::from(link.written.0.as_ref()))),
            }
        }
    }
}
